use std::collections::HashMap;
use chrono::{DateTime, Utc};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::RwLock;

#[derive(Deserialize)]
struct ServiceAccount {
    project_id: String,
    client_email: String,
    private_key: String,
}

#[derive(Serialize)]
struct JwtClaims<'a> {
    iss: &'a str,
    scope: &'static str,
    aud: &'static str,
    iat: i64,
    exp: i64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i64,
}

pub struct FirestoreClient {
    project_id: String,
    client_email: String,
    private_key: String,
    http: reqwest::Client,
    token_cache: RwLock<Option<(String, DateTime<Utc>)>>,
}

impl FirestoreClient {
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let sa: ServiceAccount = serde_json::from_str(raw)
            .map_err(|e| format!("Invalid FIREBASE_SERVICE_ACCOUNT_JSON: {}", e))?;
        Ok(Self {
            project_id: sa.project_id,
            client_email: sa.client_email,
            private_key: sa.private_key,
            http: reqwest::Client::new(),
            token_cache: RwLock::new(None),
        })
    }

    fn base_url(&self) -> String {
        format!(
            "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents",
            self.project_id
        )
    }

    async fn access_token(&self) -> Result<String, String> {
        let now = Utc::now();
        {
            let guard = self.token_cache.read().await;
            if let Some((tok, exp)) = guard.as_ref() {
                if *exp > now + chrono::Duration::seconds(60) {
                    return Ok(tok.clone());
                }
            }
        }

        let iat = now.timestamp();
        let claims = JwtClaims {
            iss: &self.client_email,
            scope: "https://www.googleapis.com/auth/datastore",
            aud: "https://oauth2.googleapis.com/token",
            iat,
            exp: iat + 3600,
        };
        let key = EncodingKey::from_rsa_pem(self.private_key.as_bytes())
            .map_err(|e| format!("Invalid service account private_key: {}", e))?;
        let jwt = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &key)
            .map_err(|e| format!("JWT encode failed: {}", e))?;

        let resp = self.http
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", &jwt),
            ])
            .send()
            .await
            .map_err(|e| format!("Token request failed: {}", e))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("OAuth2 error: {}", txt));
        }

        let tr: TokenResponse = resp.json().await.map_err(|e| e.to_string())?;
        let exp = now + chrono::Duration::seconds(tr.expires_in);
        *self.token_cache.write().await = Some((tr.access_token.clone(), exp));
        Ok(tr.access_token)
    }

    fn doc_to_map(doc: &Value) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Some(fields) = doc.get("fields").and_then(|f| f.as_object()) {
            for (k, v) in fields {
                let s = v.get("stringValue")
                    .and_then(|x| x.as_str())
                    .map(|x| x.to_string())
                    .or_else(|| v.get("booleanValue").and_then(|x| x.as_bool()).map(|b| b.to_string()))
                    .or_else(|| v.get("integerValue").and_then(|x| x.as_str()).map(|x| x.to_string()))
                    .unwrap_or_default();
                map.insert(k.clone(), s);
            }
        }
        map
    }

    fn map_to_fields(map: &HashMap<String, String>) -> Value {
        let mut fields = serde_json::Map::new();
        for (k, v) in map {
            fields.insert(k.clone(), json!({ "stringValue": v }));
        }
        json!({ "fields": fields })
    }

    pub async fn list_collection(&self, collection: &str) -> Result<Vec<HashMap<String, String>>, String> {
        let token = self.access_token().await?;
        let mut out = Vec::new();
        let mut page_token: Option<String> = None;

        loop {
            let mut url = format!("{}/{}?pageSize=1000", self.base_url(), collection);
            if let Some(pt) = &page_token {
                url.push_str(&format!("&pageToken={}", pt));
            }
            let resp = self.http.get(&url).bearer_auth(&token).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(format!("Firestore list {} failed: {}", collection, txt));
            }
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            if let Some(docs) = val.get("documents").and_then(|d| d.as_array()) {
                for d in docs {
                    out.push(Self::doc_to_map(d));
                }
            }
            match val.get("nextPageToken").and_then(|t| t.as_str()) {
                Some(t) if !t.is_empty() => page_token = Some(t.to_string()),
                _ => break,
            }
        }
        Ok(out)
    }

    pub async fn get_doc(&self, collection: &str, doc_id: &str) -> Result<Option<HashMap<String, String>>, String> {
        let token = self.access_token().await?;
        let url = format!("{}/{}/{}", self.base_url(), collection, doc_id);
        let resp = self.http.get(&url).bearer_auth(&token).send().await.map_err(|e| e.to_string())?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Firestore get {}/{} failed: {}", collection, doc_id, txt));
        }
        let val: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(Some(Self::doc_to_map(&val)))
    }

    pub async fn upsert_doc(&self, collection: &str, doc_id: &str, data: &HashMap<String, String>) -> Result<(), String> {
        let token = self.access_token().await?;
        let url = format!("{}/{}/{}", self.base_url(), collection, doc_id);
        let resp = self.http
            .patch(&url)
            .bearer_auth(&token)
            .json(&Self::map_to_fields(data))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Firestore upsert {}/{} failed: {}", collection, doc_id, txt));
        }
        Ok(())
    }

    pub async fn create_doc(&self, collection: &str, data: &HashMap<String, String>) -> Result<(), String> {
        let token = self.access_token().await?;
        let url = format!("{}/{}", self.base_url(), collection);
        let resp = self.http
            .post(&url)
            .bearer_auth(&token)
            .json(&Self::map_to_fields(data))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Firestore create {} failed: {}", collection, txt));
        }
        Ok(())
    }

    pub async fn query_eq(&self, collection: &str, field: &str, value: &str) -> Result<Vec<HashMap<String, String>>, String> {
        let token = self.access_token().await?;
        let url = format!("{}:runQuery", self.base_url());
        let body = json!({
            "structuredQuery": {
                "from": [{ "collectionId": collection }],
                "where": {
                    "fieldFilter": {
                        "field": { "fieldPath": field },
                        "op": "EQUAL",
                        "value": { "stringValue": value }
                    }
                }
            }
        });
        let resp = self.http.post(&url).bearer_auth(&token).json(&body).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Firestore query {} failed: {}", collection, txt));
        }
        let arr: Vec<Value> = resp.json().await.map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for item in arr {
            if let Some(doc) = item.get("document") {
                out.push(Self::doc_to_map(doc));
            }
        }
        Ok(out)
    }
}
