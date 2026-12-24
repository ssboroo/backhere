$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=Join-Path $env:LOCALAPPDATA 'BackHere\drafts'
[void][IO.Directory]::CreateDirectory($root)
$scope=[Security.Cryptography.DataProtectionScope]::CurrentUser
function Protect-Draft([byte[]]$data,[string]$label,[string]$kind,[string]$position){
 if (!$data.Length -or $data.Length -gt 52428800){throw 'Size'}
 $sha=[Security.Cryptography.SHA256]::Create()
 try{
  $key=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($kind+$label))).Replace('-','').Substring(0,20)
  $hash=[BitConverter]::ToString($sha.ComputeHash($data)).Replace('-','')
 } finally {$sha.Dispose()}
 $old=@(Get-ChildItem -LiteralPath $root -Filter "$key-*.bh" | Sort-Object LastWriteTimeUtc -Descending)
 if($old.Count -and $old[0].Name.Contains($hash)){return}
 $header=[Text.Encoding]::UTF8.GetBytes((@{label=$label;kind=$kind;position=$position;time=[DateTime]::Now.ToString('yyyy-MM-dd HH:mm:ss')}|ConvertTo-Json -Compress))
 $stream=[IO.MemoryStream]::new()
 try{
  $stream.Write([BitConverter]::GetBytes([int]$header.Length),0,4)
  $stream.Write($header,0,$header.Length)
  $stream.Write($data,0,$data.Length)
  $cipher=[Security.Cryptography.ProtectedData]::Protect($stream.ToArray(),$null,$scope)
 } finally {$stream.Dispose()}
 $out=Join-Path $root "$key-$hash-$([guid]::NewGuid()).bh"
 [IO.File]::WriteAllBytes("$out.partial",$cipher)
 [IO.File]::Move("$out.partial",$out)
 $old | Select-Object -Skip 4 | Remove-Item -Force
}
function Read-Draft([string]$file){
 if([IO.Path]::GetFileName($file) -ne $file -or $file -notmatch '^[a-f0-9-]+\.bh$'){throw 'Invalid name'}
 $path=Join-Path $root $file
 if((Get-Item -LiteralPath $path).Length -gt 55000000){throw 'Size'}
 $raw=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($path),$null,$scope)
 $n=[BitConverter]::ToInt32($raw,0)
 if($n -lt 1 -or $n -gt 100000 -or $n+4 -ge $raw.Length){throw 'Header'}
 $h=[Text.Encoding]::UTF8.GetString($raw,4,$n)|ConvertFrom-Json
 if($h.kind -notin @('xml','xlsx','xlsm','xls','xlsb')){throw 'Format'}
 $h|Add-Member -NotePropertyName file -NotePropertyValue $file
 if($env:BH_RESTORE){
  if([IO.Path]::GetExtension($env:BH_RESTORE) -ne ('.'+$h.kind)){throw 'Extension'}
  $dest=[IO.File]::Open($env:BH_RESTORE,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write)
  try{$dest.Write($raw,4+$n,$raw.Length-4-$n)} finally {$dest.Dispose()}
 }
 return $h
}
if($env:BH_ACTION -eq 'verify'){
 if($env:LOCALAPPDATA -ne (Join-Path $env:RUNNER_TEMP 'draft-test')){throw 'Outside test'}
 $bytes=[Text.Encoding]::UTF8.GetBytes('Өмнөх ажил')
 Protect-Draft $bytes 'test' 'xml' '22'
 $file=(Get-ChildItem -LiteralPath $root -Filter '*.bh'|Select-Object -First 1).Name
 $env:BH_RESTORE=Join-Path $root 'restored.xml'
 [void](Read-Draft $file)
 if([Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($env:BH_RESTORE)) -ne 'Өмнөх ажил'){throw 'Restore'}
 $blocked=$false
 try{[void](Read-Draft $file)}catch{$blocked=$true}
 if(!$blocked){throw 'Overwrite'}
 'DPAPI draft round trip and overwrite protection passed'
 exit 0
}
if($env:BH_ACTION -eq 'restore'){
 [void](Read-Draft $env:BH_FILE)
 '[]'
 exit 0
}
$count=0
$errors=0
if($env:BH_ACTION -eq 'save'){
 try{$word=[Runtime.InteropServices.Marshal]::GetActiveObject('Word.Application')}catch{$word=$null}
 if($word){
  foreach($doc in @($word.Documents)){
   try{
    if($doc.Saved){continue}
    if($doc.HasPassword -or $doc.ProtectionType -ne -1 -or $doc.Permission.Enabled){throw 'Protected'}
    $pos=''
    try{$pos='Word · '+$doc.Windows.Item(1).Selection.Start}catch{}
    Protect-Draft ([Text.Encoding]::UTF8.GetBytes($doc.WordOpenXML)) ([string]$doc.FullName) 'xml' $pos
    $count++
   }catch{$errors++}
  }
 }
 try{$xl=[Runtime.InteropServices.Marshal]::GetActiveObject('Excel.Application')}catch{$xl=$null}
 if($xl){
  foreach($book in @($xl.Workbooks)){
   $tmp=$null
   try{
    if($book.Saved -or $book.IsAddin -or !$book.Windows.Item(1).Visible){continue}
    if($book.HasPassword -or $book.Permission.Enabled){throw 'Protected'}
    $kind=switch([int]$book.FileFormat){51{'xlsx'} 52{'xlsm'} 50{'xlsb'} 56{'xls'} default{throw 'Format'}}
    if($book.HasVBProject -and $kind -eq 'xlsx'){throw 'Macros'}
    $pos=[string]$book.ActiveSheet.Name
    try{$pos+='!'+$book.Windows.Item(1).ActiveCell.Address($false,$false)}catch{}
    $tmp=Join-Path $root (([guid]::NewGuid().ToString())+'.'+$kind)
    $book.SaveCopyAs($tmp)
    if((Get-Item -LiteralPath $tmp).Length -gt 52428800){throw 'Size'}
    Protect-Draft ([IO.File]::ReadAllBytes($tmp)) ([string]$book.FullName) $kind $pos
    $count++
   }catch{$errors++}finally{if($tmp){Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue}}
  }
 }
}
$rows=@()
Get-ChildItem -LiteralPath $root -Filter '*.bh' | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 30 | ForEach-Object {
 try{$rows+=Read-Draft $_.Name}catch{$errors++}
}
@{rows=$rows;count=$count;errors=$errors}|ConvertTo-Json -Compress -Depth 4
