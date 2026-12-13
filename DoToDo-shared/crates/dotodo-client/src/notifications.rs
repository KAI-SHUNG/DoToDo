use crate::{ClientError, DoToDoClient, HttpMethod, Transport};
use dotodo_protocol::{AckRequest, Notification, NotificationId, SnoozeRequest};

impl<T: Transport> DoToDoClient<T> {
    pub async fn list_notifications(&self) -> Result<Vec<Notification>, ClientError> {
        let http = self.build_request(HttpMethod::Get, "/notifications");
        self.send_json::<(), _>(http, None).await
    }

    pub async fn ack_notification(
        &self,
        id: NotificationId,
        req: &AckRequest,
    ) -> Result<(), ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/notifications/{id}/ack"));
        self.send_no_content(http, Some(req)).await
    }

    pub async fn snooze_notification(
        &self,
        id: NotificationId,
        minutes: u32,
    ) -> Result<(), ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/notifications/{id}/snooze"));
        let body = SnoozeRequest { minutes };
        self.send_no_content(http, Some(&body)).await
    }
}
