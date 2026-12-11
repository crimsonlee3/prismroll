// Render a unit page's code-drawn layers to transparent PNGs at 2x:
// print.png = meter scales + printed labels (under the needles); glass.png = meter glass (over).
const {chromium}=require('playwright');
(async()=>{const [,,file,outdir]=process.argv;const b=await chromium.launch();
const p=await b.newPage({viewport:{width:3200,height:2000},deviceScaleFactor:2});
await p.goto('file://'+file);await p.waitForTimeout(600);
await p.click('[data-z="1"]');await p.waitForTimeout(200);
const info=await p.evaluate(()=>{document.documentElement.style.background='transparent';document.body.style.background='transparent';
  document.querySelector('header').style.display='none';document.querySelector('.notes').style.display='none';document.getElementById('grip').style.display='none';
  document.querySelector('main').style.padding='0';
  const pl=document.getElementById('plate');pl.style.transform='none';const st=document.getElementById('stage');st.style.width=pl.style.width;st.style.height=pl.style.height;
  return {w:parseFloat(pl.style.width),h:parseFloat(pl.style.height)};});
const shot=async(name,fn)=>{await p.evaluate(fn);const box=await (await p.$('#plate')).boundingBox();
  await p.screenshot({path:outdir+'/'+name,clip:box,omitBackground:true});};
await shot('print.png',()=>{document.querySelector('#plate>img.fp').style.visibility='hidden';
  document.querySelectorAll('.ctl').forEach(e=>e.style.visibility='hidden');
  document.querySelectorAll('.meter img, .meter .glass').forEach(e=>e.style.visibility='hidden');});
await shot('glass.png',()=>{document.querySelectorAll('.meter svg:not(.glass)').forEach(e=>e.style.visibility='hidden');
  document.querySelectorAll('#plate>svg').forEach(e=>e.style.visibility='hidden');
  document.querySelectorAll('.meter .glass').forEach(e=>e.style.visibility='visible');});
console.log(JSON.stringify(info));await b.close();})();
