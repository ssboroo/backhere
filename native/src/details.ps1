
$ErrorActionPreference='Stop';$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new()
[Console]::InputEncoding=[Text.UTF8Encoding]::new()
$inputData=[Console]::In.ReadToEnd() | ConvertFrom-Json
$result=@{}
try { $shell=New-Object -ComObject Shell.Application; foreach($w in @($shell.Windows())) {
 $key=[string]$w.HWND; if($w.Document.Folder.Self.Path){$result[$key]=@{kind='folder';target=[string]$w.Document.Folder.Self.Path;position='';unsaved=$false}}
}} catch {}
try { $word=[Runtime.InteropServices.Marshal]::GetActiveObject('Word.Application'); foreach($doc in @($word.Documents)){foreach($w in @($doc.Windows)){
 $result[[string]$w.Hwnd]=@{kind='document';target=$(if($doc.Path){[string]$doc.FullName}else{''});position='';unsaved=(!$doc.Saved)}
}}} catch {}
try { $excel=[Runtime.InteropServices.Marshal]::GetActiveObject('Excel.Application'); foreach($book in @($excel.Workbooks)){foreach($w in @($book.Windows)){
 $result[[string]$w.Hwnd]=@{kind='document';target=$(if($book.Path){[string]$book.FullName}else{''});position=[string]$book.ActiveSheet.Name;unsaved=(!$book.Saved)}
}}} catch {}
try { Add-Type -AssemblyName UIAutomationClient
 foreach($entry in @($inputData)){
  if($entry.app -notin @('chrome.exe','msedge.exe','firefox.exe','brave.exe','vivaldi.exe','opera.exe')){continue}
  try {
   $window=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]([long]$entry.hwnd))
   $condition=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
   foreach($edit in $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)){
    if($edit.Current.IsOffscreen -or $edit.Current.BoundingRectangle.Top -gt ($window.Current.BoundingRectangle.Top+160)){continue}
    if($edit.Current.AutomationId -notin @('addressEditBox','urlbar-input') -and $edit.Current.Name -notmatch '(?i)address|location|adresse|direcci[oó]n|адрес|хаяг|地址|アドレス|주소|عنوان|adres'){continue}
    $pattern=$null
    if($edit.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern) -and $pattern.Current.Value -match '^https?://'){
     $result[[string]$entry.hwnd]=@{kind='browser';target=[string]$pattern.Current.Value;position='';unsaved=$false};break
    }
   }
  }catch{}
 }
}catch{}
$result | ConvertTo-Json -Depth 5 -Compress
