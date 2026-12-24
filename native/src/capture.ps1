
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new()
$target=''; $position=''
$name=(Get-Process -Id PROCESS_ID -ErrorAction SilentlyContinue).ProcessName
if($name -eq 'explorer') {
 $s=New-Object -ComObject Shell.Application
 $w=@($s.Windows()) | Where-Object {$_.HWND -eq WINDOW_ID} | Select-Object -First 1
 if($w) { $i=@($w.Document.SelectedItems()); if($i.Count -gt 0){$target=$i[0].Path} }
} elseif($name -in @('chrome','msedge','firefox','brave','vivaldi','opera')) {
 Add-Type -AssemblyName UIAutomationClient
 $window=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]WINDOW_ID)
 $condition=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
 $edits=$window.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
 foreach($edit in $edits) {
  $r=$edit.Current.BoundingRectangle
  if($r.Top -lt $window.Current.BoundingRectangle.Top -or $r.Top -gt ($window.Current.BoundingRectangle.Top+160) -or $edit.Current.IsOffscreen){continue}
  if($edit.Current.AutomationId -notin @('addressEditBox','urlbar-input') -and $edit.Current.Name -notmatch '(?i)address|location|adresse|direcci[oó]n|endere[cç]o|адрес|хаяг|地址|アドレス|주소|عنوان|adres'){continue}
  $pattern=$null
  if($edit.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern)) {
   $value=$pattern.Current.Value
   if($value -match '^https?://[^/\s]+') {$target=$value; break}
   if($edit.Current.AutomationId -eq 'addressEditBox' -and $value -match '^[\w-]+(\.[\w-]+)+([/:?#].*)?$') {$target='https://'+$value; break}
  }
 }
} elseif($name -eq 'WINWORD') {
 $word=[Runtime.InteropServices.Marshal]::GetActiveObject('Word.Application')
 if($word.ActiveWindow.Hwnd -eq WINDOW_ID -and $word.ActiveDocument.Path) {
  $target=$word.ActiveDocument.FullName
  $position='Page '+$word.Selection.Information(3)
 }
} elseif($name -eq 'EXCEL') {
 $excel=[Runtime.InteropServices.Marshal]::GetActiveObject('Excel.Application')
 if(($excel.Hwnd -eq WINDOW_ID -or $excel.ActiveWindow.Hwnd -eq WINDOW_ID) -and $excel.ActiveWorkbook.Path) {
  $target=$excel.ActiveWorkbook.FullName
  $position=$excel.ActiveSheet.Name+'!'+$excel.ActiveCell.Address($false,$false)
 }
}
@{target=$target;position=$position} | ConvertTo-Json -Compress
