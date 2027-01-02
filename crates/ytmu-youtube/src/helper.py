"""Answers ytmu's requests using ytmusicapi and yt-dlp. Started and owned by ytmu-youtube.

Reads one JSON request per line from stdin and writes one JSON reply per line to
stdout. Replies carry the id of their request and may come in any order:

    {"id": 0, "method": "search", "query": "carefree"}
    {"id": 0, "ok": [{"id": "sMcWOaJFuw0", "title": "Carefree", ...}]}

    {"id": 2, "method": "similar", "track": "sMcWOaJFuw0"}
    {"id": 2, "ok": [{"id": "LrM_Y39Gmhk", ...}]}

    {"id": 3, "method": "home"}
    {"id": 3, "ok": [{"title": "New releases", "items": [{"collection": {...}}, ...]}]}

    {"id": 4, "method": "tracks", "collection": "OLAK5uy_..."}
    {"id": 4, "ok": [{"id": "sMcWOaJFuw0", ...}]}

    {"id": 5, "method": "lyrics", "track": "Ei8UnOPJX7w"}
    {"id": 5, "ok": {"lines": [{"text": "Hello, it's me", "start": 6370}, ...], "source": ...}}

    {"id": 1, "method": "resolve", "track": "sMcWOaJFuw0"}
    {"id": 1, "ok": {"url": "https://...", "expires": 1798900000}}
    {"id": 1, "error": {"kind": "unavailable", "message": "..."}}
"""

import json
import os
import re
import shutil
import signal
import sys
import threading
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import parse_qs, urlsplit

# Everything but lookups has its own workers, so they never wait behind slow lookups.
# One for looking ahead, one for the track the user chose, and one in case the
# user changes their mind, as a lookup that has started can't be stopped.
RESOLVE_WORKERS = 3
# Two, so that a stalled search doesn't hold up the next one.
SEARCH_WORKERS = 2
SEARCH_LIMIT = 20
HOME_SHELVES = 12
COLLECTION_LIMIT = 200
ARTWORK_WIDTH = 112
COVER_WIDTH = 226
LARGE_ARTWORK_WIDTH = 720

# Keep the real stdout for replies, and send everything else that gets printed,
# including by child processes, to stderr.
replies = os.fdopen(os.dup(1), "w", encoding="utf-8")
os.dup2(2, 1)
replies_lock = threading.Lock()
worker = threading.local()


class SetupError(Exception):
    pass


def reply(request_id, **outcome):
    with replies_lock:
        replies.write(json.dumps({"id": request_id, **outcome}) + "\n")
        replies.flush()


def find_deno():
    try:
        import deno

        return deno.find_deno_bin()
    except (ImportError, FileNotFoundError):
        return shutil.which("deno")


def create_downloader():
    try:
        import yt_dlp
    except ImportError as error:
        raise SetupError("yt-dlp is not installed for this Python") from error

    deno = find_deno()
    if deno is None:
        raise SetupError("Deno is not installed")

    return yt_dlp.YoutubeDL(
        {
            "quiet": True,
            "noprogress": True,
            "noplaylist": True,
            "format": "bestaudio",
            "socket_timeout": 10,
            "js_runtimes": {"deno": {"path": deno}},
            # We need one plain audio URL, so don't fetch these.
            "extractor_args": {"youtube": {"skip": ["hls", "dash", "translated_subs"]}},
        }
    )


def music():
    if not hasattr(worker, "music"):
        try:
            from ytmusicapi import YTMusic
        except ImportError as error:
            raise SetupError("ytmusicapi is not installed for this Python") from error
        worker.music = YTMusic()
    return worker.music


def to_track(song, thumbnails, duration):
    return {
        "id": song["videoId"],
        "title": song["title"],
        "artists": artists(song),
        "album": (song.get("album") or {}).get("name"),
        "duration": duration,
        "artwork_url": pick_image(thumbnails, ARTWORK_WIDTH),
        "large_artwork_url": large_image(thumbnails),
    }


def artists(item):
    return [artist["name"] for artist in item.get("artists") or []]


def pick_image(images, width):
    """The smallest image that is still sharp, as some are as large as a video."""
    sharp = [image for image in images if image["width"] >= width]
    if sharp:
        return sharp[0]["url"]
    return images[-1]["url"] if images else None


def large_image(images):
    """Google's image server makes square covers in any size that is asked for."""
    url = pick_image(images, LARGE_ARTWORK_WIDTH)
    size = f"=w{LARGE_ARTWORK_WIDTH}-h{LARGE_ARTWORK_WIDTH}-"
    return url and re.sub(r"=w(\d+)-h\1-", size, url)


def home(request):
    shelves = [
        {
            "title": shelf["title"],
            "items": [item for item in map(to_shelf_item, shelf["contents"]) if item],
        }
        for shelf in music().get_home(limit=HOME_SHELVES)
    ]
    return [shelf for shelf in shelves if shelf["items"]]


def to_shelf_item(item):
    """None for what ytmu can't show, such as artists and podcasts."""
    if not item:
        return None
    images = item.get("thumbnails") or []
    if item.get("videoId"):
        return {"song": to_track(item, images, None)}
    # Albums have their songs in a playlist too.
    playlist = item.get("audioPlaylistId") or item.get("playlistId")
    if not playlist:
        return None
    return {
        "collection": {
            "id": playlist,
            "title": item["title"],
            "description": item.get("description") or ", ".join(artists(item)),
            "artwork_url": pick_image(images, COVER_WIDTH),
        }
    }


def tracks(request):
    # Without an account, YouTube Music's album and playlist pages have a form
    # that ytmusicapi can't read. The queue it would play has the same songs.
    queue = music().get_watch_playlist(playlistId=request["collection"], limit=COLLECTION_LIMIT)
    return from_queue(queue)


def search(request):
    songs = music().search(request["query"], filter="songs", limit=SEARCH_LIMIT)
    return [
        to_track(song, song.get("thumbnails") or [], song.get("duration_seconds"))
        for song in songs
        if song.get("videoId") and song.get("isAvailable", True)
    ]


def similar(request):
    """The songs YouTube Music itself would play after this one."""
    return from_queue(music().get_watch_playlist(videoId=request["track"], radio=True))


def lyrics(request):
    """None if the song has no lyrics."""
    page = music().get_watch_playlist(videoId=request["track"], limit=1).get("lyrics")
    found = music().get_lyrics(page, timestamps=True) if page else None
    if not found:
        return None
    if found["hasTimestamps"]:
        lines = [{"text": line.text, "start": line.start_time} for line in found["lyrics"]]
    else:
        lines = [{"text": line, "start": None} for line in found["lyrics"].splitlines()]
    return {"lines": lines, "source": found["source"]}


def from_queue(queue):
    return [
        to_track(song, song.get("thumbnail") or [], seconds(song.get("length")))
        for song in queue["tracks"]
        if song.get("videoId") and song.get("videoType") != "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"
    ]


def seconds(length):
    """Turns "1:02:05" into 3725."""
    if not length:
        return None
    total = 0
    for part in length.split(":"):
        total = total * 60 + int(part)
    return total


def downloader():
    """Each worker keeps its own yt-dlp, which isn't safe to share."""
    if not hasattr(worker, "downloader"):
        worker.downloader = create_downloader()
    return worker.downloader


def resolve(request):
    url = "https://www.youtube.com/watch?v=" + request["track"]
    info = downloader().extract_info(url, download=False)
    # YouTube puts the moment a stream expires, in Unix time, in its address.
    expires = parse_qs(urlsplit(info["url"]).query).get("expire")
    return {"url": info["url"], "expires": int(expires[0]) if expires else None}


def causes(error):
    """The error itself, then everything that led to it."""
    seen = set()
    while error is not None and id(error) not in seen:
        seen.add(id(error))
        yield error
        exc_info = getattr(error, "exc_info", None)
        error = (
            (exc_info[1] if exc_info else None)
            or getattr(error, "cause", None)
            or error.__cause__
            or error.__context__
        )


def describe(error):
    if isinstance(error, SetupError):
        return {"kind": "setup", "message": str(error)}

    from requests.exceptions import ConnectionError, Timeout
    from yt_dlp.networking.exceptions import TransportError
    from yt_dlp.utils import ExtractorError, YoutubeDLError

    chain = list(causes(error))
    if any(isinstance(e, (TransportError, ConnectionError, Timeout)) for e in chain):
        # The root cause is the clearest, such as "Connection refused".
        return {"kind": "connection", "message": str(chain[-1])}
    for e in chain:
        if isinstance(e, ExtractorError):
            return {"kind": "unavailable", "message": e.orig_msg}
    kind = "unavailable" if isinstance(error, YoutubeDLError) else "internal"
    return {"kind": kind, "message": str(error)}


def handle(method, request):
    try:
        reply(request["id"], ok=method(request))
    except Exception as error:
        reply(request["id"], error=describe(error))


def main():
    sys.stdin.reconfigure(encoding="utf-8")  # Windows would use an older encoding

    # Ctrl+C in a terminal reaches us too, but stopping is up to ytmu: when it
    # exits, stdin closes and the loop below ends.
    signal.signal(signal.SIGINT, signal.SIG_IGN)

    quick = ThreadPoolExecutor(SEARCH_WORKERS)
    methods = {
        "search": (search, quick),
        "home": (home, quick),
        "tracks": (tracks, quick),
        "similar": (similar, quick),
        "lyrics": (lyrics, quick),
        "resolve": (resolve, ThreadPoolExecutor(RESOLVE_WORKERS)),
    }
    for line in sys.stdin:
        request = json.loads(line)
        method, pool = methods[request["method"]]
        pool.submit(handle, method, request)

    # ytmu has gone, so nobody is waiting for lookups still in progress.
    os._exit(0)


main()
