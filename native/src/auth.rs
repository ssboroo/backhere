use anyhow::{ensure,Result};
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use rsa::{RsaPublicKey,BigUint,pkcs1v15::Pkcs1v15Sign};
use winreg::{RegKey,enums::*,RegValue};
use windows_sys::Win32::{Foundation::LocalFree,Security::Cryptography::*};
use std::{path::Path,fs,ptr::{null,null_mut}};
use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD as B64};
const KEY:&str=r"Software\RainyStudio\BackHere\Licensing";
const N:&str="4098779835716456564411955298525093925847783424040838636263379800006531810199324079172804336546747406082558866941705219565534726583897123952309519783514232279213909395719824644801767581783431059068603497324018223792720466147312514039658287487325386041338744440150840589987121750698317752831504202524959447903617304068903487886424480754679558130448032770947841414591173222102633470304875982162906565079066417840339054560254622155270344904113166398034863503649069235384929613535184986175145602675087095382539670328075636482904213601867490203258033542377525621541484613669120794541475108662343591061676842539847397301066236162495142334136465927824943689187486758559423760037206389901383023519855112514834353615118079656338872475950781942437576099809644521341000554528312761004313811830223954892733403498834843081302977784436980854468824526944109892353711052483882705471782884214090022374322935112798793208462511487051129115746419";
pub fn device()->Result<String>{
 let machine:String=RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(r"SOFTWARE\Microsoft\Cryptography",KEY_READ|KEY_WOW64_64KEY)?.get_value("MachineGuid")?;
 let user=["LOGNAME","USER","LNAME","USERNAME"].iter().find_map(|k|std::env::var(k).ok().filter(|s|!s.is_empty())).ok_or(anyhow::anyhow!("Windows user"))?;
 let hash=format!("{:X}",Sha256::digest(format!("BackHere-v1|{machine}|{}",user.to_lowercase())));
 Ok(format!("BH-{}",&hash[..32]))
}
fn verify(token:&str,id:&str)->Result<()> {
 ensure!(token.len()<=6000);
 let parts:Vec<_>=token.split('.').collect();
 ensure!(parts.len()==3 && parts[0]=="BH1");
 let raw=B64.decode(parts[1])?;
 let key=RsaPublicKey::new(BigUint::parse_bytes(N.as_bytes(),10).unwrap(),65537u32.into())?;
 key.verify(Pkcs1v15Sign::new::<Sha256>(),&Sha256::digest(&raw),&B64.decode(parts[2])?)?;
 let v:serde_json::Value=serde_json::from_slice(&raw)?;
 ensure!(v["product"]=="BackHere" && v["plan"]=="lifetime" && v["version"]==1 && v["device"]==id);
 ensure!(v["customer"].as_str().is_some_and(|s|(1..=160).contains(&s.chars().count())) && v["id"].as_str().is_some_and(|s|s.chars().count()<=100));
 Ok(())
}
fn crypt(mut data:Vec<u8>,decrypt:bool)->Result<Vec<u8>>{unsafe{
 ensure!(data.len()<=30000);
 let input=CRYPT_INTEGER_BLOB{cbData:data.len() as u32,pbData:data.as_mut_ptr()};
 let mut out=std::mem::zeroed();
 let ok=if decrypt {CryptUnprotectData(&input,null_mut(),null(),null(),null(),1,&mut out)}
 else {CryptProtectData(&input,null(),null(),null(),null(),1,&mut out)};
 ensure!(ok!=0,"Windows DPAPI");
 let v=std::slice::from_raw_parts(out.pbData,out.cbData as usize).to_vec();
 LocalFree(out.pbData.cast());
 Ok(v)
}}
#[derive(Serialize,Deserialize)]
struct State {version:u8,device:String,start:f64,seen:f64,token:String}
fn remaining(start:f64,seen:f64,now:f64)->Result<u64>{
 ensure!(now+300.>=seen,"Системийн цагаа шалгана уу");
 Ok((start+259200.-seen.max(now)) as u64)
}
pub fn check(dir:&Path,id:&str,activation:Option<&str>)->Result<(bool,String)> {
 let now=crate::now();
 let mut state=State{version:1,device:id.into(),start:now,seen:now,token:String::new()};
 let path=dir.join("license-state.dat");
 let (key,_)=RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?;
 let mut entries=Vec::new();
 if path.try_exists()? {ensure!(path.metadata()?.len()<=30000);entries.push(fs::read(&path)?);}
 match key.get_raw_value("State"){
 Ok(v)=>{ensure!(v.vtype==REG_BINARY);entries.push(v.bytes)},
 Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),
 Err(e)=>return Err(e.into())
 }
 for bytes in entries {
 let old:State=serde_json::from_slice(&crypt(bytes,true)?)?;
 ensure!(old.version==1 && old.device==id && old.start>=0. && old.seen>=old.start && old.seen<=253402300799.);
 state.start=state.start.min(old.start);state.seen=state.seen.max(old.seen);
 if verify(&old.token,id).is_ok(){state.token=old.token;}
 }
 if let Some(token)=activation{verify(token.trim(),id)?;state.token=token.trim().into();}
 let result=if !state.token.is_empty(){(true,"Байнгын лиценз".into())}else{
 let t=remaining(state.start,state.seen,now)?;
 (t>0,if t>0 {format!("Туршилт · {} цаг {} мин",t/3600,t%3600/60)}else{"Туршилт дууссан".into()})
 };
 let bytes=crypt(serde_json::to_vec(&state)?,false)?;
 let temp=dir.join("license-native.tmp");
 fs::write(&temp,&bytes)?;fs::rename(temp,path)?;
 key.set_raw_value("State",&RegValue{bytes,vtype:REG_BINARY})?;
 Ok(result)
}
#[test]fn trial(){assert_eq!(remaining(10.,10.,10.).unwrap(),259200);assert_eq!(remaining(0.,10.,259200.).unwrap(),0);assert!(remaining(0.,400.,1.).is_err());assert!(verify("BH1.YQ.Yg","x").is_err());}
#[test]fn dpapi(){assert_eq!(crypt(crypt(vec![1,2,3],false).unwrap(),true).unwrap(),vec![1,2,3]);}
