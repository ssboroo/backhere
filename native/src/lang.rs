use std::sync::{OnceLock,RwLock};
use std::collections::BTreeMap;
#[derive(serde::Deserialize)]
struct Catalog { keys:Vec<String>, rows:BTreeMap<String,Vec<String>> }
static CATALOG:OnceLock<Catalog>=OnceLock::new();
static LANG:RwLock<String>=RwLock::new(String::new());
fn catalog()->&'static Catalog{
 CATALOG.get_or_init(||serde_json::from_str(include_str!("../../desktop/locales.json")).expect("BackHere languages"))
}
pub fn set(lang:String){*LANG.write().unwrap()=lang;}
pub fn languages()->impl Iterator<Item=&'static String>{catalog().rows.keys()}
pub fn tr(key:&'static str)->&'static str{
 let c=catalog();
 let code=LANG.read().unwrap();
 let row=c.rows.get(&*code).or_else(||c.rows.get("mn")).unwrap();
 c.keys.iter().position(|k|k==key).and_then(|i|row.get(i)).map(String::as_str).unwrap_or(key)
}
#[test]fn languages_exist(){assert!(languages().count()>=30);set("mn".into());assert_ne!(tr("save"),"save");}
