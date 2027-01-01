use std::{future::Future, pin::Pin, time::Duration};

use gpui_kit::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};

const TIMEOUT: Duration = Duration::from_secs(15);

/// Lets GPUI download images. It supports nothing else.
pub struct ImageClient(ureq::Agent);

impl ImageClient {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT));
        Self(config.build().into())
    }
}

type ResponseFuture = Pin<Box<dyn Future<Output = anyhow::Result<Response<AsyncBody>>> + Send>>;

impl HttpClient for ImageClient {
    fn send(&self, request: Request<AsyncBody>) -> ResponseFuture {
        let agent = self.0.clone();
        let url = request.uri().to_string();

        // ureq waits for the network, so run it on a thread meant for that.
        Box::pin(blocking::unblock(move || {
            let (parts, mut body) = agent.get(url).call()?.into_parts();
            let bytes = body.read_to_vec()?;
            Ok(Response::from_parts(parts, AsyncBody::from(bytes)))
        }))
    }

    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }
}
