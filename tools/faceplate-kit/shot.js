// Screenshot a built page: node shot.js <page.html> <out.png> [width]   (needs playwright)
const {chromium}=require('playwright');
(async()=>{const [,,file,out,w]=process.argv;const b=await chromium.launch();const p=await b.newPage({viewport:{width:+(w||1500),height:900}});
const errs=[];p.on('pageerror',e=>errs.push(e.message));await p.goto('file://'+require('path').resolve(file));await p.waitForTimeout(1500);
await p.screenshot({path:out});console.log(errs.length?'ERRORS '+JSON.stringify(errs):'no page errors');await b.close();})();
