use crate::{ClientError, DoToDoClient, HttpMethod, Transport};
use dotodo_protocol::{MetaResponse, PatchSettings, Settings};

impl<T: Transport> DoToDoClient<T> {
    pub async fn meta(&self) -> Result<MetaResponse, ClientError> {
        let http = self.build_request(HttpMethod::Get, "/meta");
        self.send_json::<(), _>(http, None).await
    }

    pub async fn get_settings(&self) -> Result<Settings, ClientError> {
        let http = self.build_request(HttpMethod::Get, "/settings");
        self.send_json::<(), _>(http, None).await
    }

    pub async fn patch_settings(&self, patch: &PatchSettings) -> Result<Settings, ClientError> {
        let http = self.build_request(HttpMethod::Patch, "/settings");
        self.send_json(http, Some(patch)).await
    }
}
