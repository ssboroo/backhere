#![windows_subsystem="windows"]
mod auth;
fn now()->f64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()}
fn main(){println!("{:?}",auth::device());}