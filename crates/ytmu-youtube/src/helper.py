"""Answers ytmu's requests using ytmusicapi and yt-dlp. Started and owned by ytmu-youtube.

Reads one JSON request per line from stdin and writes one JSON reply per line to
stdout. Replies carry the id of their request and may come in any order:

    {"id": 0, "method": "search", "query": "carefree"}
    {"id": 0, "ok": [{"id": "sMcWOaJFuw0", "title": "Carefree", ...}]}

    {"id": 1, "method": "resolve", "track": "sMcWOaJFuw0"}
    {"id": 1, "ok": {"url": "https://..."}}
    {"id": 1, "error": {"kind": "unavailable", "message": "..."}}
"""

import json
import os
import shutil
import signal
import sys
import threading
from concurrent.futures import ThreadPoolExecutor

# Searches get their own workers, so they never wait behind slow lookups.
RESOLVE_WORKERS = 2
# Two, so that a stalled search doesn't hold up the next one.
SEARCH_WORKERS = 2
SEARCH_LIMIT = 20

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


def search(request):
    songs = music().search(request["query"], filter="songs", limit=SEARCH_LIMIT)
    return [
        {
            "id": song["videoId"],
            "title": song["title"],
            "artists": [artist["name"] for artist in song.get("artists") or []],
            "album": (song.get("album") or {}).get("name"),
            "duration": song.get("duration_seconds"),
            # The last one is the largest.
            "artwork_url": song["thumbnails"][-1]["url"] if song.get("thumbnails") else None,
        }
        for song in songs
        if song.get("videoId") and song.get("isAvailable", True)
    ]


def downloader():
    """Each worker keeps its own yt-dlp, which isn't safe to share."""
    if not hasattr(worker, "downloader"):
        worker.downloader = create_downloader()
    return worker.downloader


def resolve(request):
    url = "https://www.youtube.com/watch?v=" + request["track"]
    info = downloader().extract_info(url, download=False)
    return {"url": info["url"]}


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
    # Ctrl+C in a terminal reaches us too, but stopping is up to ytmu: when it
    # exits, stdin closes and the loop below ends.
    signal.signal(signal.SIGINT, signal.SIG_IGN)

    methods = {
        "search": (search, ThreadPoolExecutor(SEARCH_WORKERS)),
        "resolve": (resolve, ThreadPoolExecutor(RESOLVE_WORKERS)),
    }
    for line in sys.stdin:
        request = json.loads(line)
        method, pool = methods[request["method"]]
        pool.submit(handle, method, request)

    # ytmu has gone, so nobody is waiting for lookups still in progress.
    os._exit(0)


main()
