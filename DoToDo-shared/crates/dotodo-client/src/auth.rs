use crate::{ClientError, DoToDoClient, HttpMethod, Transport};
use dotodo_protocol::{
    CreateTokenRequest, LoginRequest, LoginResponse, RenameSessionRequest, SessionId, SessionInfo,
    TokenInfo,
};

impl<T: Transport> DoToDoClient<T> {
    pub async fn login(&self, req: &LoginRequest) -> Result<LoginResponse, ClientError> {
        let http = self.build_request(HttpMethod::Post, "/auth/login");
        self.send_json(http, Some(req)).await
    }

    pub async fn session(&self) -> Result<SessionInfo, ClientError> {
        let http = self.build_request(HttpMethod::Get, "/auth/session");
        self.send_json::<(), _>(http, None).await
    }

    pub async fn logout(&self) -> Result<(), ClientError> {
        let http = self.build_request(HttpMethod::Post, "/auth/logout");
        self.send_no_content::<()>(http, None).await
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, ClientError> {
        let http = self.build_request(HttpMethod::Get, "/sessions");
        self.send_json::<(), _>(http, None).await
    }

    pub async fn rename_session(
        &self,
        id: SessionId,
        name: impl Into<String>,
    ) -> Result<SessionInfo, ClientError> {
        let http = self.build_request(HttpMethod::Patch, &format!("/sessions/{id}"));
        let body = RenameSessionRequest { name: name.into() };
        self.send_json(http, Some(&body)).await
    }

    pub async fn revoke_session(&self, id: SessionId) -> Result<(), ClientError> {
        let http = self.build_request(HttpMethod::Delete, &format!("/sessions/{id}"));
        self.send_no_content::<()>(http, None).await
    }

    pub async fn create_token(&self, req: &CreateTokenRequest) -> Result<TokenInfo, ClientError> {
        let http = self.build_request(HttpMethod::Post, "/tokens");
        self.send_json(http, Some(req)).await
    }
}
