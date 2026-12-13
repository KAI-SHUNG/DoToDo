use crate::{ClientError, DoToDoClient, HttpMethod, Transport};
use dotodo_protocol::{Channel, ChannelId, ChannelTestResponse, NewChannel, PatchChannel};

impl<T: Transport> DoToDoClient<T> {
    pub async fn list_channels(&self) -> Result<Vec<Channel>, ClientError> {
        let http = self.build_request(HttpMethod::Get, "/channels");
        self.send_json::<(), _>(http, None).await
    }

    pub async fn create_channel(&self, input: &NewChannel) -> Result<Channel, ClientError> {
        let http = self.build_request(HttpMethod::Post, "/channels");
        self.send_json(http, Some(input)).await
    }

    pub async fn patch_channel(
        &self,
        id: ChannelId,
        patch: &PatchChannel,
    ) -> Result<Channel, ClientError> {
        let http = self.build_request(HttpMethod::Patch, &format!("/channels/{id}"));
        self.send_json(http, Some(patch)).await
    }

    pub async fn delete_channel(&self, id: ChannelId) -> Result<(), ClientError> {
        let http = self.build_request(HttpMethod::Delete, &format!("/channels/{id}"));
        self.send_no_content::<()>(http, None).await
    }

    pub async fn test_channel(&self, id: ChannelId) -> Result<ChannelTestResponse, ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/channels/{id}/test"));
        self.send_json::<(), _>(http, None).await
    }
}
