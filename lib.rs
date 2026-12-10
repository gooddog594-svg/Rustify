use tauri::Manager;
use std::{sync::Mutex,io::{Read,Write},net::TcpListener};
use serde_json::{Value,json};
use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Sha256,Digest};
use rand::RngCore;
#[derive(Default, Clone)] struct Credentials { access: String, refresh: String, client_id: String, expires: Option<std::time::Instant> }
#[derive(Default)] struct Session(Mutex<Credentials>);
fn http_client() -> &'static reqwest::Client {
 static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
 CLIENT.get_or_init(|| reqwest::Client::builder()
  .connect_timeout(std::time::Duration::from_secs(10))
  .timeout(std::time::Duration::from_secs(25))
  .pool_idle_timeout(std::time::Duration::from_secs(60))
  .build().expect("HTTP client initialization failed"))
}
#[tauri::command]
fn providers(session: tauri::State<'_, Session>) -> Value {
 json!([{"id":"spotify","name":"Spotify","available":true,"connected":!session.0.lock().unwrap().access.is_empty()}, {"id":"apple","name":"Apple Music","available":false}, {"id":"local","name":"Local music","available":false}])
}
#[tauri::command]
fn disconnect(session: tauri::State<'_, Session>) { *session.0.lock().unwrap()=Credentials::default(); }
async fn access_token(session: &Session) -> Result<String,String> {
 let old=session.0.lock().unwrap().clone();
 if old.access.is_empty(){return Err("Connect Spotify first".into())}
 if old.expires.is_some_and(|t|t>std::time::Instant::now()){return Ok(old.access)}
 let v:Value=http_client().post("https://accounts.spotify.com/api/token").form(&[("grant_type","refresh_token"),("refresh_token",old.refresh.as_str()),("client_id",old.client_id.as_str())]).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|format!("Reconnect Spotify: {e}"))?.json().await.map_err(|e|e.to_string())?;
 let access=v["access_token"].as_str().ok_or("Missing access token")?.to_owned();
 let mut current=session.0.lock().unwrap();
 if current.access!=old.access{return Err("Session changed; retry".into())}
 *current=Credentials{access:access.clone(),refresh:v["refresh_token"].as_str().unwrap_or(&old.refresh).to_owned(),client_id:old.client_id,expires:Some(std::time::Instant::now()+std::time::Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60)))};
 Ok(access)
}

fn random()->String{let mut b=[0u8;32];rand::thread_rng().fill_bytes(&mut b);URL_SAFE_NO_PAD.encode(b)}
#[tauri::command]
async fn login(app:tauri::AppHandle,client_id:String,session:tauri::State<'_,Session>)->Result<(),String>{
 let verifier=random();let state=random();let challenge=URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
 let redirect="http://127.0.0.1:43821/callback";
 let listener=TcpListener::bind("127.0.0.1:43821").map_err(|e|e.to_string())?;listener.set_nonblocking(true).map_err(|e|e.to_string())?;
 let mut auth=url::Url::parse("https://accounts.spotify.com/authorize").unwrap();auth.query_pairs_mut().append_pair("client_id",&client_id).append_pair("response_type","code").append_pair("redirect_uri",redirect).append_pair("code_challenge_method","S256").append_pair("code_challenge",&challenge).append_pair("state",&state).append_pair("scope","streaming user-read-email user-read-private user-library-read playlist-read-private user-read-playback-state user-modify-playback-state");
 tauri_plugin_opener::OpenerExt::opener(&app).open_url(auth.as_str(), None::<&str>).map_err(|e|e.to_string())?;
 let code=tauri::async_runtime::spawn_blocking(move||->Result<String,String>{let start=std::time::Instant::now();loop{if start.elapsed().as_secs()>180{return Err("Login timed out".into())} match listener.accept(){Ok((mut stream,_))=>{stream.set_read_timeout(Some(std::time::Duration::from_secs(3))).ok();let mut buf=[0;8192];let n=stream.read(&mut buf).map_err(|e|e.to_string())?;let request=String::from_utf8_lossy(&buf[..n]);let path=request.split_whitespace().nth(1).unwrap_or("");let u=url::Url::parse(&format!("http://localhost{}",path)).map_err(|e|e.to_string())?;let q:std::collections::HashMap<_,_>=u.query_pairs().into_owned().collect();if u.path()!="/callback"||q.get("state")!=Some(&state){let _=stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");continue}let _=stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 24\r\n\r\nReturn to Rustify now.  ");return q.get("code").cloned().ok_or("Authorization declined".into())},Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>std::thread::sleep(std::time::Duration::from_millis(100)),Err(e)=>return Err(e.to_string())}}}).await.map_err(|e|e.to_string())??;
 let r=http_client().post("https://accounts.spotify.com/api/token").form(&[("grant_type","authorization_code"),("code",&code),("redirect_uri",redirect),("client_id",&client_id),("code_verifier",&verifier)]).send().await.map_err(|e|e.to_string())?;let v:Value=r.json().await.map_err(|e|e.to_string())?;*session.0.lock().unwrap()=Credentials{access:v["access_token"].as_str().ok_or("Spotify authorization failed")?.into(),refresh:v["refresh_token"].as_str().unwrap_or_default().into(),client_id,expires:Some(std::time::Instant::now()+std::time::Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60)))};Ok(())}
#[tauri::command]
async fn playback_token(session:tauri::State<'_,Session>)->Result<String,String>{access_token(&session).await}
#[tauri::command]
async fn music(provider:String,action:String,query:Option<String>,session:tauri::State<'_,Session>)->Result<Value,String>{if provider!="spotify" {return Err("Provider not implemented".into())} let token=access_token(&session).await?;let c=http_client();let base="https://api.spotify.com/v1";let r=match action.as_str(){"toggle"=>{
 let response=c.get(format!("{base}/me/player")).bearer_auth(&token).send().await.map_err(|e|e.to_string())?;
 if response.status().as_u16()==204{return Err("No active Spotify device. Open Spotify and select a device.".into())}
 let player:Value=response.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
 if player["is_playing"].as_bool().unwrap_or(false){c.put(format!("{base}/me/player/pause"))}else{c.put(format!("{base}/me/player/play"))}
 },
 "search"=>c.get(format!("{base}/search")).query(&[("q",query.unwrap_or_default()),("type","track".into()),("limit","10".into())]),"library"=>c.get(format!("{base}/me/playlists")),"transfer"=>c.put(format!("{base}/me/player")).json(&json!({"device_ids":[query.unwrap_or_default()],"play":false})),"player"=>c.get(format!("{base}/me/player")),"pause"=>c.put(format!("{base}/me/player/pause")),"resume"=>c.put(format!("{base}/me/player/play")),"next"=>c.post(format!("{base}/me/player/next")),"previous"=>c.post(format!("{base}/me/player/previous")),"play"=>c.put(format!("{base}/me/player/play")).json(&json!({"uris":[query.unwrap_or_default()]})),_=>return Err("Unknown action".into())}.bearer_auth(token).send().await.map_err(|e|e.to_string())?;let status=r.status();let body=r.text().await.map_err(|e|e.to_string())?;if !status.is_success(){
 if status.as_u16()==403 && body.to_lowercase().contains("premium"){return Err("Spotify requires Premium for this developer app or account.".into())}
 if status.as_u16()==429{return Err("Spotify rate limit reached. Please wait before retrying.".into())}
 if status.as_u16()==401{return Err("Spotify session expired. Please reconnect.".into())}
 return Err(format!("Spotify {status}: {body}"))
}Ok(serde_json::from_str(&body).unwrap_or(Value::Null))}
#[tauri::command]fn plugins(app:tauri::AppHandle,save:Option<Vec<String>>)->Result<Vec<String>,String>{let dir=app.path().app_data_dir().map_err(|e|e.to_string())?;std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;let p=dir.join("plugins.json");if let Some(v)=save{if v.iter().any(|s|! ["violet","compact","contrast"].contains(&s.as_str())){return Err("Unknown plugin".into())}std::fs::write(&p,serde_json::to_vec(&v).unwrap()).map_err(|e|e.to_string())?;return Ok(v)}match std::fs::read(p){Ok(b)=>serde_json::from_slice(&b).map_err(|e|e.to_string()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(vec![]),Err(e)=>Err(e.to_string())}}
#[tauri::command]
fn bracket_hotkeys(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
 #[cfg(desktop)] {
  use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, Code};
  let manager = app.global_shortcut();
  let keys = [Shortcut::new(None, Code::BracketLeft), Shortcut::new(None, Code::BracketRight)];
  if enabled {
   if manager.is_registered(keys[0]) && manager.is_registered(keys[1]) { return Ok(()); }
   manager.register(keys[0]).map_err(|e| e.to_string())?;
   if let Err(e) = manager.register(keys[1]) { let _ = manager.unregister(keys[0]); return Err(e.to_string()); }
  } else {
   for key in keys { if manager.is_registered(key) { manager.unregister(key).map_err(|e| e.to_string())?; } }
  }
  Ok(())
 }
 #[cfg(not(desktop))] { let _ = (app, enabled); Err("Global hotkeys are desktop only".into()) }
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){{let builder=tauri::Builder::default();
#[cfg(desktop)]
let builder=builder.plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app,shortcut,event|{
 use tauri_plugin_global_shortcut::{Code,ShortcutState};
 use tauri::Emitter;
 if event.state()==ShortcutState::Pressed {let action=match shortcut.key {Code::BracketRight|Code::ArrowRight=>"next",Code::BracketLeft|Code::ArrowLeft=>"previous",Code::Space=>"toggle",_=>return};let _=app.emit("playback-shortcut",action);}
}).build()).setup(|app|{use tauri_plugin_global_shortcut::GlobalShortcutExt;for key in ["Ctrl+Shift+Right","Ctrl+Shift+Left","Ctrl+Shift+Space"] {if let Err(e)=app.global_shortcut().register(key){eprintln!("Shortcut {key}: {e}");}} Ok(())});
builder.plugin(tauri_plugin_opener::init()).manage(Session::default()).invoke_handler(tauri::generate_handler![login,music,plugins,providers,disconnect,playback_token,bracket_hotkeys]).run(tauri::generate_context!()).expect("Rustify failed")}}
