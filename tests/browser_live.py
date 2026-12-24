from playwright.sync_api import sync_playwright
import tempfile,pathlib,threading,http.server,os
root=os.getcwd()
class Handler(http.server.BaseHTTPRequestHandler):
 def do_GET(self):
  self.send_response(200);self.send_header('Content-Type','text/html');self.end_headers()
  self.wfile.write(b'<title>Draft</title><input id="note"><div style="height:4000px">long page</div>')
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
with sync_playwright() as p:
 c=p.chromium.launch_persistent_context(tempfile.mkdtemp(),channel='chromium',headless=True,args=['--disable-extensions-except='+root,'--load-extension='+root,'--no-sandbox'])
 w=c.service_workers[0] if c.service_workers else c.wait_for_event("serviceworker",timeout=12000)
 page=c.pages[0]
 page.goto('http://127.0.0.1:'+str(server.server_port)+'/a')
 page.fill('#note','unsaved draft')
 tab=c.new_page()
 tab.goto(w.url.replace('worker.js','popup.html'))
 tab.wait_for_timeout(500)
 tab.on('pageerror',lambda e: print('error',e))
 print(tab.evaluate('async()=>{const data=await Session.capture("chrome.exe");return [data.windows.length,data.windows[0].tabs.length]}'))
 opened=tab.evaluate('async()=>{const data=await Session.capture("chrome.exe");data.windows[0].tabs[0].url=data.windows[0].tabs[0].url.replace("/a","/b");data.windows[0].tabs[0].group={id:1,title:"Work",color:"blue",collapsed:false};return await chrome.runtime.sendMessage({action:"restore",data})}')
 print(opened)
 assert opened['opened']==1 and opened['missed']==0
 tab.wait_for_timeout(1000)
 reused=tab.evaluate('async()=>{const data=await Session.capture("chrome.exe"); data.windows=data.windows.filter(w=>w.tabs[0].url.endsWith("/b")); return [data.windows[0].tabs[0].group, await chrome.runtime.sendMessage({action:"restore",data})]}')
 print(reused)
 assert reused[0]['title']=='Work' and reused[1]['reused']==1
 original=tab.evaluate('async()=>{const data=await Session.capture("chrome.exe");data.windows=data.windows.filter(w=>w.tabs[0].url.endsWith("/a"));return await chrome.runtime.sendMessage({action:"restore",data})}')
 assert original["reused"]==1 and original["opened"]==0
 assert page.input_value('#note')=='unsaved draft'
 print("Original draft remains")
 c.close()
