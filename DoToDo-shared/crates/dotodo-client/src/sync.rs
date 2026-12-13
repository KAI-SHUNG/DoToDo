use crate::{ClientError, DoToDoClient, HttpMethod, Transport};
use dotodo_protocol::{SseTicketResponse, SyncResponse};

impl<T: Transport> DoToDoClient<T> {
    pub async fn sync(&self, since: u64, limit: Option<u32>) -> Result<SyncResponse, ClientError> {
        let path = match limit {
            Some(l) => format!("/sync?since={since}&limit={l}"),
            None => format!("/sync?since={since}"),
        };
        let http = self.build_request(HttpMethod::Get, &path);
        self.send_json::<(), _>(http, None).await
    }

    pub async fn events_ticket(&self) -> Result<SseTicketResponse, ClientError> {
        let http = self.build_request(HttpMethod::Post, "/events/ticket");
        self.send_json::<(), _>(http, None).await
    }
}
