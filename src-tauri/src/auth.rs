use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthCreds {
    pub username: String,
    pub uuid: String,
    pub token: String,
    pub user_type: String, // "msa" | "legacy"
}

pub fn offline_creds(username: &str) -> AuthCreds {
    let clean = username.trim();
    let final_name = if clean.is_empty() { "Jugador" } else { clean };
    let final_name: String = final_name.chars().take(16).collect();
    let id = Uuid::new_v3(&Uuid::NAMESPACE_DNS, final_name.as_bytes());
    AuthCreds {
        username: final_name,
        uuid: id.to_string(),
        token: "0".to_string(),
        user_type: "legacy".to_string(),
    }
}

fn random_urlsafe(bytes_len: usize) -> String {
    let mut buf = vec![0u8; bytes_len];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(&buf)
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

const LOGIN_DONE_HTML: &str = r#"<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>CobbleMMO Network</title>
<style>
  body { margin:0; min-height:100vh; display:flex; align-items:center; justify-content:center;
         background:#0b0d12; color:#f3f0ff; font-family:system-ui,-apple-system,sans-serif; text-align:center; }
  .box { padding:36px 42px; border-radius:16px; background:#12151e; border:1px solid rgba(248,192,0,.35); max-width:420px; }
  h1 { margin:0 0 10px; font-size:22px; color:#f8c000; }
  p { margin:0; font-size:14px; color:rgba(226,222,255,.78); line-height:1.55; }
</style>
</head>
<body>
  <div class="box">
    <h1>Sesión iniciada</h1>
    <p>Ya puedes cerrar esta pestaña y volver al launcher de CobbleMMO Network.</p>
  </div>
</body>
</html>"#;

/// Full Microsoft OAuth 2.0 + PKCE flow via system browser and loopback redirect.
pub async fn login_microsoft<F>(
    client: &Client,
    client_id: &str,
    mut on_status: F,
) -> Result<(AuthCreds, String), String>
where
    F: FnMut(String, bool) + Send,
{
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("No se pudo abrir puerto local para login: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{}", port);

    let state = random_urlsafe(24);
    let verifier = random_urlsafe(48);
    let challenge = pkce_challenge(&verifier);

    let mut auth_url = Url::parse("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize")
        .map_err(|e| e.to_string())?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("scope", "XboxLive.signin offline_access")
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");

    open::that(auth_url.as_str())
        .map_err(|e| format!("No se pudo abrir el navegador: {}", e))?;
    on_status(
        "Inicia sesión en el navegador que se abrió y vuelve aquí…".to_string(),
        true,
    );

    // Wait up to 5 minutes for loopback redirect
    let query_path = tokio::time::timeout(Duration::from_secs(300), async {
        loop {
            let (mut socket, _) = listener
                .accept()
                .await
                .map_err(|e| format!("Error recibiendo redirección: {}", e))?;
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            let path = first_line.split_whitespace().nth(1).unwrap_or("/");

            let body = LOGIN_DONE_HTML;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;

            if path.contains("code=") || path.contains("error=") {
                return Ok::<String, String>(path.to_string());
            }
        }
    })
    .await
    .map_err(|_| "Tiempo de inicio de sesión agotado.".to_string())??;

    let callback_url = Url::parse(&format!("{}{}", redirect_uri, query_path))
        .map_err(|e| format!("URL de callback inválida: {}", e))?;

    let mut code = None;
    let mut got_state = None;
    let mut err_desc = None;
    for (k, v) in callback_url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.to_string()),
            "state" => got_state = Some(v.to_string()),
            "error_description" | "error" => err_desc = Some(v.to_string()),
            _ => {}
        }
    }

    if let Some(e) = err_desc {
        return Err(format!("Login cancelado o denegado: {}", e));
    }
    if got_state.as_deref() != Some(state.as_str()) {
        return Err("Estado OAuth inválido (posible intercepción).".to_string());
    }
    let auth_code = code.ok_or_else(|| "No se recibió el código de autorización.".to_string())?;

    on_status("Paso 1/5: Obteniendo token OAuth…".to_string(), true);
    let token_resp = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", auth_code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("Error OAuth: {}", e))?;

    let token_json: serde_json::Value = token_resp
        .json()
        .await
        .map_err(|e| format!("Respuesta OAuth inválida: {}", e))?;

    let ms_access = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            let err = token_json
                .get("error_description")
                .or_else(|| token_json.get("error"))
                .and_then(|v| v.as_str())
                .unwrap_or("Error de token");
            format!("OAuth: {}", err)
        })?
        .to_string();
    let refresh_token = token_json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let creds = complete_mc_chain(client, &ms_access, &mut on_status).await?;
    Ok((creds, refresh_token))
}

/// Silently refreshes an existing Microsoft session using the stored refresh token.
pub async fn refresh_microsoft(
    client: &Client,
    client_id: &str,
    refresh_token: &str,
) -> Result<(AuthCreds, String), String> {
    let resp = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let ms_access = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Sesión expirada".to_string())?
        .to_string();
    let new_refresh = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .unwrap_or(refresh_token)
        .to_string();

    let mut noop = |_s: String, _b: bool| {};
    let creds = complete_mc_chain(client, &ms_access, &mut noop).await?;
    Ok((creds, new_refresh))
}

async fn complete_mc_chain<F>(
    client: &Client,
    ms_access_token: &str,
    on_status: &mut F,
) -> Result<AuthCreds, String>
where
    F: FnMut(String, bool),
{
    on_status("Paso 2/5: Autenticando con Xbox Live…".to_string(), true);
    let xbl_resp = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", ms_access_token)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("Error Xbox Live: {}", e))?;
    let xbl: serde_json::Value = xbl_resp.json().await.map_err(|e| e.to_string())?;
    let xbl_token = xbl
        .get("Token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Xbox Live no devolvió token.".to_string())?;
    let uhs = xbl
        .pointer("/DisplayClaims/xui/0/uhs")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Xbox Live no devolvió uhs.".to_string())?;

    on_status("Paso 3/5: Verificando XSTS…".to_string(), true);
    let xsts_resp = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("Error XSTS: {}", e))?;
    let xsts: serde_json::Value = xsts_resp.json().await.map_err(|e| e.to_string())?;
    if let Some(xerr) = xsts.get("XErr").and_then(|v| v.as_u64()) {
        let msg = match xerr {
            2148916233 => "Esta cuenta Microsoft no tiene perfil de Xbox creado.",
            2148916235 => "Xbox Live no está disponible en tu región.",
            2148916238 => "Cuenta de menor de edad: requiere añadirla a un grupo familiar.",
            _ => "Error de verificación XSTS en Xbox.",
        };
        return Err(msg.to_string());
    }
    let xsts_token = xsts
        .get("Token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "XSTS no devolvió token.".to_string())?;

    on_status("Paso 4/5: Obteniendo token de Minecraft…".to_string(), true);
    let mc_resp = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={};{}", uhs, xsts_token)
        }))
        .send()
        .await
        .map_err(|e| format!("Error auth Minecraft: {}", e))?;
    let mc_json: serde_json::Value = mc_resp.json().await.map_err(|e| e.to_string())?;
    let mc_token = mc_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Minecraft no devolvió access_token.".to_string())?
        .to_string();

    on_status("Paso 5/5: Cargando perfil de Minecraft…".to_string(), true);
    let profile_resp = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc_token)
        .send()
        .await
        .map_err(|e| format!("Error perfil Minecraft: {}", e))?;
    if !profile_resp.status().is_success() {
        return Err("Esta cuenta no posee Minecraft Java Edition.".to_string());
    }
    let profile: serde_json::Value = profile_resp.json().await.map_err(|e| e.to_string())?;
    let name = profile
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Perfil sin nombre.".to_string())?
        .to_string();
    let uid = profile
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Perfil sin UUID.".to_string())?
        .to_string();

    Ok(AuthCreds {
        username: name,
        uuid: uid,
        token: mc_token,
        user_type: "msa".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_creds_deterministic_and_bounded() {
        let a = offline_creds("Entrenador");
        let b = offline_creds("Entrenador");
        assert_eq!(a.uuid, b.uuid);
        assert_eq!(a.user_type, "legacy");
        assert_eq!(offline_creds("   ").username, "Jugador");
        assert_eq!(offline_creds("NombreDemasiadoLargo123").username.chars().count(), 16);
    }
}
