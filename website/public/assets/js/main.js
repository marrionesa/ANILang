(()=>{
  'use strict';
  const root=document.documentElement, article=document.querySelector('.article'), sidebar=document.querySelector('[data-sidebar]'), toc=document.querySelector('.toc'), themeButton=document.querySelector('[data-theme],.theme-status');
  const storage=()=>{try{return localStorage.getItem('anilang-theme')}catch(_){return null}};
  const save=value=>{try{localStorage.setItem('anilang-theme',value)}catch(_) {}};
  const setTheme=value=>{root.dataset.theme=value;save(value);if(themeButton)themeButton.textContent=value==='light'?'☀ Light theme':'☾ Dark theme'};
  setTheme(storage()==='light'?'light':'dark');
  themeButton?.addEventListener('click',event=>{event.preventDefault();event.stopPropagation();setTheme(root.dataset.theme==='light'?'dark':'light')});
  const updateToc=()=>{if(!toc||!article)return;toc.innerHTML='<div class="toc-title">On this page</div>';article.querySelectorAll('h2,h3').forEach((heading,index)=>{if(!heading.id)heading.id='section-'+index;const link=document.createElement('a');link.href='#'+heading.id;link.textContent=heading.textContent;toc.appendChild(link)})};
  const wire=()=>document.querySelectorAll('a[href]').forEach(link=>{if(link.dataset.anilang||link.origin!==location.origin||link.pathname==='/'||link.pathname.startsWith('/assets/'))return;link.dataset.anilang='1';link.addEventListener('click',async event=>{event.preventDefault();event.stopPropagation();try{const response=await fetch(link.href,{headers:{'X-Anilang-Navigation':'fragment'}});if(!response.ok)throw new Error(response.status);const doc=new DOMParser().parseFromString(await response.text(),'text/html'),source=doc.querySelector('main,.article');if(!source||!source.innerHTML.trim())throw new Error('empty fragment');article.innerHTML=source.innerHTML;document.title=doc.title||'Anilang Documentation';history.pushState({},'',link.href);updateToc();wire();window.scrollTo(0,0)}catch(error){console.error(error)}})});
  document.querySelector('[data-menu]')?.addEventListener('click',event=>{event.preventDefault();event.stopPropagation();sidebar?.classList.toggle('open')});
  updateToc();wire();
})();
