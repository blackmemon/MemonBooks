// usage: node render.js outdir jobsfile ; job: name|theme|layout|WxH|collapsed|label[|click:text...]
const {chromium}=require('playwright');const fs=require('fs');
const LAY={default:'Default',compact:'Compact',mini:'Mini',float:'Floating',top:'Top Nav',hyb:'Hybrid'};
(async()=>{
 const out=process.argv[2];fs.mkdirSync(out,{recursive:true});
 const jobs=fs.readFileSync(process.argv[3],'utf8').split('\n').filter(l=>l.trim()&&!l.startsWith('#'));
 const b=await chromium.launch({executablePath:process.env.CHROME||undefined});
 for(const j of jobs){
  const [name,theme,layout,wh,col,label,...rest]=j.split('|');const [w,h]=wh.split('x').map(Number);
  const p=await b.newPage({viewport:{width:w,height:h}});
  await p.goto('file://'+require('path').resolve(__dirname,'../../docs/artifact-design/Memonbooks.html')+'');await p.waitForTimeout(3500);const f=p.frames()[1];const fr=rest.find(r=>r.startsWith('frame:'));if(fr){const [fw,fh]=fr.slice(6).split('x').map(Number);await (await f.frameElement()).evaluate((e,a)=>{e.style.width=a[0]+'px';e.style.height=a[1]+'px';e.setAttribute('width',a[0]);e.setAttribute('height',a[1])},[fw,fh]);await p.waitForTimeout(500)}
  const isDark=async()=>p.evaluate(()=>!!document.querySelector('.apx.dark,.apx[data-theme=dark]')||getComputedStyle(document.querySelector('.apx')||document.body).backgroundColor==='rgb(0, 0, 0)');
  if(theme==='light'){await f.click('[aria-label="Toggle theme"]');await p.waitForTimeout(300)}
  if(layout!=='default'){await f.click('[aria-label="Customize"]').catch(()=>{});await p.waitForTimeout(300);await f.getByText(LAY[layout],{exact:true}).first().click().catch(()=>{});await p.waitForTimeout(300);await p.keyboard.press('Escape');await f.click('[aria-label="Close"]').catch(()=>{});}
  if(col==='1'){await f.click('[aria-label="Toggle sidebar"]').catch(()=>{});await p.waitForTimeout(200)}
  if(label&&label!=='-'){if(fr&&+fr.slice(6).split('x')[0]<1024){await f.click('[aria-label="Open menu"]').catch(()=>console.log('menu fail'));await p.waitForTimeout(400)}await f.locator('.ni',{hasText:label}).first().click().catch(e=>console.log('nav fail',label));await p.waitForTimeout(500)}
  for(const r of rest){const [k,v]=[r.slice(0,r.indexOf(':')),r.slice(r.indexOf(':')+1)];if(k==='click'){await f.getByText(v,{exact:true}).first().click().catch(()=>console.log('click fail',v));await p.waitForTimeout(400)}if(k==='clicklast'){await f.getByText(v,{exact:true}).last().click().catch(()=>console.log('click fail',v));await p.waitForTimeout(400)}if(k==='tab'){await f.locator('.tabs button',{hasText:new RegExp('^'+v.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')+'$')}).first().click().catch(()=>console.log('tab fail',v));await p.waitForTimeout(400)}if(k==='cell'){await f.locator('button.alk',{hasText:new RegExp('^(▸ )?'+v.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')+'$')}).first().click().catch(()=>console.log('cell fail',v));await p.waitForTimeout(400)}if(k==='key'){await p.keyboard.press(v);await p.waitForTimeout(400)}if(k==='aria'){await f.click(`[aria-label="${v}"]`).catch(()=>console.log('aria fail',v));await p.waitForTimeout(400)}}
  await p.waitForTimeout(300);await (await f.frameElement()).screenshot({path:`${out}/${name}.png`});await p.close();
 }
 await b.close();
})();
