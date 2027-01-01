import{ey as we,ez as be,eA as $e,eB as re,eC as le,eD as he,eE as Ve,r as ie,v as Fe,dJ as _e}from"./index-xlICHLN9.js";let ce=null;function Be(){try{const n=globalThis.AudioContext||globalThis.webkitAudioContext;return n?(ce??=new n,ce.state==="suspended"&&ce.resume().catch(()=>{}),ce):null}catch{return null}}function Le(n=!1){const a=Be();if(a)try{const t=a.currentTime,r=Math.floor(a.sampleRate*.05),p=a.createBuffer(1,r,a.sampleRate),y=p.getChannelData(0);for(let M=0;M<r;M++)y[M]=(Math.random()*2-1)*(1-M/r)**5;const g=a.createBufferSource(),c=a.createBiquadFilter(),l=a.createGain();g.buffer=p,c.type="bandpass",c.frequency.value=n?1700:1250,c.Q.value=1.4,l.gain.value=n?.9:.65,g.connect(c).connect(l).connect(a.destination);const o=a.createOscillator(),f=a.createGain();o.type="sine",o.frequency.setValueAtTime(n?230:180,t),o.frequency.exponentialRampToValueAtTime(70,t+.1),f.gain.setValueAtTime(1e-4,t),f.gain.exponentialRampToValueAtTime(n?.55:.4,t+.004),f.gain.exponentialRampToValueAtTime(1e-4,t+.12),o.connect(f).connect(a.destination),g.start(t),o.start(t),o.stop(t+.14)}catch{}}const We={win:[523.25,659.25,783.99,1046.5],lose:[392,329.63,261.63],draw:[440,440]};function Ze(n){const a=Be(),t=We[n];if(!(!a||!t))try{const r=a.currentTime;t.forEach((p,y)=>{const g=r+y*.13,c=a.createOscillator(),l=a.createGain();c.type=n==="win"?"triangle":"sine",c.frequency.value=p,l.gain.setValueAtTime(1e-4,g),l.gain.exponentialRampToValueAtTime(.22,g+.02),l.gain.exponentialRampToValueAtTime(1e-4,g+.45),c.connect(l).connect(a.destination),c.start(g),c.stop(g+.5)})}catch{}}function Ue(n,a,t){const r=new we(n.fen);n.pgn&&r.loadPgn(n.pgn);const p=r.move(a);if(!p)throw new Error("Geçersiz hamle");const y=n.timeControl?.mode==="untimed";return{fen:r.fen(),board:r.board(),pgn:r.pgn(),turn:r.turn(),check:r.isCheck(),remainingMs:y?null:{...n.remainingMs,[p.color]:Math.max(0,n.deadlineAt-t)+(n.timeControl?.incrementSeconds||0)*1e3},deadlineAt:y?null:t+n.remainingMs[r.turn()]}}function ee(n,a=[]){const t=p=>p.map(y=>{const g=a.find(c=>String(c.id)===String(y));return g?.displayName||g?.username||"Oyuncu"}).join(", ");if(n.termination){const p=t(n.termination.userIds);return n.termination.reason==="disconnect_timeout"?`${p} bağlantıya geri dönemediği için maç sona erdi.`:`${p} masadan ayrıldığı için maç sona erdi.`}const r=Object.keys(n.playerConnections||{});return r.length?`${t(r)} bağlantısı kesildi. Yeniden bağlanması için 30 saniyelik dönüş süresi tanınıyor.`:n.status==="waiting"&&n.lastDeparture?`${t(n.lastDeparture.userIds)} masadan ayrıldı. Yeni oyuncu bekleniyor.`:""}const Ce={p:'<circle cx="22" cy="11" r="5"/><path d="M17 18h10l-2 8 5 7H14l5-7z"/><path d="M12 34h20v5H12z"/>',r:'<path d="M11 7h5v5h4V7h4v5h4V7h5v10l-5 3 1 12H15l1-12-5-3z"/><path d="M12 33h20v6H12z"/>',n:'<path d="M12 33c0-6 3-10 10-13l-7 2-5-4 7-9 1-5 6 4c9 2 10 13 7 25z"/><path d="M12 34h21v5H12z"/><path d="m17 9 7 3" fill="none"/><circle cx="23" cy="15" r="1.5" class="piece-eye"/>',b:'<path d="M22 5c-4 5-8 7-8 12 0 4 4 6 8 6s8-2 8-6c0-5-4-7-8-12z"/><path d="m25 11-5 7M18 24h8l-1 5 5 4H14l5-4z"/><path d="M12 34h20v5H12z"/>',q:'<path d="m11 13 5 4 6-7 6 7 5-4-4 14H15z"/><circle cx="10" cy="10" r="2.5"/><circle cx="22" cy="7" r="2.5"/><circle cx="34" cy="10" r="2.5"/><path d="M15 28h14l2 5H13zM12 34h20v5H12z"/>',k:'<path class="piece-cross" d="M22 3v8M18 7h8" fill="none" stroke-width="2.4"/><path d="M17 12h10l3 5-4 8h-8l-4-8z"/><path d="M17 27h10l3 6H14zM12 34h20v5H12z"/>'},Ee={p:"piyon",r:"kale",n:"at",b:"fil",q:"vezir",k:"şah"},Wn={w:"Beyaz",b:"Siyah"};function R(n,a,t){const r=document.createElement(n);return a!==void 0&&(r.textContent=a),t&&(r.className=t),r}function ue(n){const a=document.createElementNS("http://www.w3.org/2000/svg","svg");return a.setAttribute("viewBox","0 0 44 44"),a.setAttribute("aria-hidden","true"),a.classList.add("chess-piece",n.color==="w"?"piece-white":"piece-black"),a.innerHTML=Ce[Object.hasOwn(Ce,n.type)?n.type:"p"],a}function Te(n,a){try{return new we(n).moves({square:a,verbose:!0})}catch{return[]}}function Je(n,a,t,r){return n.reason==="agreement"?"Anlaşmayla beraberlik":n.reason==="time_material"?"Süre doldu, rakibin mat edecek taşı yok":n.termination?.reason==="room_inactive"?"5 dakika boyunca kimse katılmadığı için oda kapatıldı.":n.termination?ee(n):n.result?.includes("on time")?"Süre doldu":n.result?.includes("resignation")?r?t===r?"Rakibin teslim oldu":"Teslim oldun":`${Wn[t==="w"?"b":"w"]} teslim oldu`:t?"Şah mat":a?a.isStalemate()?"Pat":a.isInsufficientMaterial()?"Yetersiz taş":a.isThreefoldRepetition()?"Üç kez tekrar":"50 hamle kuralı":"Oyun bitti"}function Qe({root:n,user:a,clock:t,attempt:r,onCommand:p,onLeave:y,onRedraw:g,onRetry:c}){let l=null,o=null,f=!1,M=null,w=null,q=null,H=null,m=null,i=null,h=null,z=0,S=null,V=null;const k=(d,A,O="chess-button",s=!1)=>{const E=R("button",d,O);return E.type="button",E.onclick=()=>{if(!s){E.disabled=!0,E.setAttribute("aria-busy","true"),Promise.resolve(r(A)).finally(()=>{E.disabled=!1,E.removeAttribute("aria-busy")});return}try{Promise.resolve(A()).catch(G=>r(()=>{throw G}))}catch(G){r(()=>{throw G})}},E},U=async(d,A,O,s)=>{if(S)return;const E={roomId:M,fromFen:V.fen,state:Ue(V,{from:d,to:A,promotion:O},V.timeControl?.mode==="untimed"?null:t())};S=E,m=`${d}${A}`,Le(s);try{const G=p("move",{from:d,to:A,promotion:O});return g(),await G}catch(G){throw S===E&&(S=null,q=E.fromFen,m=null,g()),G}};return{render(d,{roomId:A,role:O,retryCommand:s,participants:E=[]}){if(!d.board)return()=>{};M!==A&&(M=A,l=null,o=null,f=!1,w=null,q=d.fen,H=d.status,m=null,i=null,h=null,S=null),S&&(d.fen===S.fromFen&&d.status==="running"?d={...d,...S.state}:S=null),V=d;const G=a(),$=O!=="player"?null:d.players.w===G.id?"w":d.players.b===G.id?"b":null,C=!S&&$===d.turn&&d.status==="running"&&O==="player";(w!==d.fen||!C)&&(l=null,i=null,w=d.fen);const Z=o??$==="b",dn=Z?"b":"w",wn=dn==="w"?"b":"w";let _=[],xn=null;try{xn=new we(d.fen),d.pgn&&(xn.loadPgn(d.pgn),_=xn.history({verbose:!0}))}catch{}const un=l?Te(d.fen,l):[],J=_.at(-1)||d.lastMove,zn=new Set(un.map(u=>u.to)),Q=d.status==="finished",hn=d.result?.startsWith("w")?"w":d.result?.startsWith("b")?"b":null,sn=Q?hn?$?hn===$?"win":"lose":"spectate":"draw":null,W=d.result==="abandoned"?"Maç tamamlanamadı":Q?sn==="win"?"Kazandın":sn==="lose"?"Kaybettin":sn==="draw"?"Berabere":`${Wn[hn]} kazandı`:"",b=Q?Je(d,xn,hn,$):"";q!==d.fen&&(q=d.fen,J&&`${J.from}${J.to}`!==m&&Le(!!J.captured),m=null),H!==d.status&&(H==="running"&&Q&&Ze(sn==="spectate"?"win":sn),H=d.status);const Y=async(u,P,an)=>{const ln=an.filter(X=>X.to===P);if(ln.length){if(l=null,f=!1,ln.some(X=>X.promotion)){i={from:u,to:P,capture:ln.some(X=>X.captured)},g();return}await U(u,P,"q",ln.some(X=>X.captured))}};n.replaceChildren();const K=R("section",void 0,"chess-shell");K.dataset.turn=d.turn;const nn=R("div",void 0,"chess-layout"),en=R("div",void 0,"chess-arena"),tn=d.timeControl?.mode==="untimed",fn={},qn=u=>{const P=d.players[u],an=P===G.id,ln=R("div",void 0,`chess-player${d.status==="running"&&d.turn===u?" is-active":""}`),X=R("span",void 0,`chess-player-dot ${u==="w"?"light":"dark"}`);X.title=Wn[u];const yn=R("div",void 0,"chess-player-info"),rn=R("strong",P?be(E.find(En=>En.id===P),an?be(G,"Sen"):"Rakip"):"Oyuncu bekleniyor");rn.title=Wn[u];const mn=R("div",void 0,"chess-player-name");mn.append(rn),Q&&hn===u&&mn.append(R("span","Kazandı","chess-tag")),yn.append(mn);const vn=R("div",void 0,"chess-captured"),Fn=u==="w"?"b":"w";for(const En of _)En.color===u&&En.captured&&vn.append(ue({type:En.captured,color:Fn}));return vn.childNodes.length&&(vn.setAttribute("aria-label","Alınan taşlar"),yn.append(vn)),fn[u]=R("div",tn?"∞":"","chess-clock"),fn[u].setAttribute("aria-label",tn?`${Wn[u]} · Süresiz`:`${Wn[u]} saati`),ln.append(X,yn,fn[u]),ln};en.append(qn(wn));const Tn=R("div",void 0,"chess-board-frame"),Ln=R("div",void 0,`chess-board${C?" can-move":""}`);Ln.setAttribute("role","group"),Ln.setAttribute("aria-label","Satranç tahtası"),Ln.addEventListener("click",u=>{u.detail&&Date.now()-z<120&&(u.stopPropagation(),u.preventDefault())},!0);let T=null;const In=(u,P)=>{const an=n.getRootNode().elementFromPoint?.(u,P)?.closest(".chess-square");return an&&Ln.contains(an)?an:null},Pn=()=>{window.removeEventListener("pointermove",Zn),window.removeEventListener("pointerup",Gn),window.removeEventListener("pointercancel",Vn),window.removeEventListener("blur",Vn),T&&(T.cell.hasPointerCapture?.(T.pointerId)&&T.cell.releasePointerCapture(T.pointerId),T.ghost?.remove(),T.cell.classList.remove("is-drag-source"),T.over?.classList.remove("is-drop-hover"),T=null)},Zn=u=>{if(!T||u.pointerId!==T.pointerId)return;if(u.pointerType==="mouse"&&u.buttons===0)return Vn(u);if(!T.ghost){if(Math.hypot(u.clientX-T.x,u.clientY-T.y)<5)return;T.ghost=ue(T.piece),T.ghost.classList.add("chess-drag-ghost"),T.ghost.style.width=`${T.width}px`,T.ghost.style.height=`${T.height}px`,n.append(T.ghost),T.cell.classList.add("is-drag-source")}T.ghost.style.left=`${u.clientX-T.grabX}px`,T.ghost.style.top=`${u.clientY-T.grabY}px`;const P=In(u.clientX,u.clientY);P!==T.over&&(T.over?.classList.remove("is-drop-hover"),P?.classList.contains("is-legal")&&P.classList.add("is-drop-hover"),T.over=P)},Gn=u=>{if(!T||u.pointerId!==T.pointerId)return;if(!T.ghost)return Pn();z=Date.now();const{from:P,moves:an}=T,ln=In(u.clientX,u.clientY)?.dataset.square;Pn(),ln&&ln!==P&&an.some(X=>X.to===ln)?Y(P,ln,an).catch(X=>r(()=>{throw X})):(l=ln===P?P:null,g())},Vn=u=>{!T||u.pointerId!=null&&u.pointerId!==T.pointerId||(Pn(),g())};for(let u=0;u<8;u++)for(let P=0;P<8;P++){const an=Z?7-u:u,ln=Z?7-P:P,X=`${"abcdefgh"[ln]}${8-an}`,yn=d.board[an][ln],rn=k("",async()=>{if(C){if(yn?.color===$){l=l===X?null:X,i=null,g();return}l&&zn.has(X)?await Y(l,X,un):(l=null,g())}},`chess-square ${(an+ln)%2?"dark":"light"}`,!0);rn.dataset.square=X,rn.setAttribute("aria-label",`${X}${yn?` ${Wn[yn.color]} ${Ee[yn.type]}`:""}${zn.has(X)?" · geçerli hedef":""}`),rn.setAttribute("aria-pressed",String(l===X)),rn.tabIndex=(l?X===l:u===7&&P===0)?0:-1,rn.classList.toggle("is-selected",l===X),rn.classList.toggle("is-last-move",J?.from===X||J?.to===X),rn.classList.toggle("is-legal",zn.has(X)),rn.classList.toggle("is-capture",un.some(mn=>mn.to===X&&mn.captured)),rn.classList.toggle("is-check",!!d.check&&yn?.type==="k"&&yn.color===d.turn),yn&&rn.append(ue(yn)),P===0&&rn.append(R("span",String(8-an),"chess-rank")),u===7&&rn.append(R("span","abcdefgh"[ln],"chess-file")),C&&yn?.color===$&&(rn.classList.add("is-draggable"),rn.onpointerdown=mn=>{if(mn.button!==0||mn.isPrimary===!1||i||T)return;const vn=rn.querySelector(".chess-piece").getBoundingClientRect(),Fn=Te(d.fen,X),En=new Map(Fn.map(Dn=>[Dn.to,Dn]));for(const Dn of Ln.children){const ae=En.get(Dn.dataset.square);Dn.classList.toggle("is-selected",Dn===rn),Dn.classList.toggle("is-legal",!!ae),Dn.classList.toggle("is-capture",!!ae?.captured)}mn.isTrusted&&rn.setPointerCapture?.(mn.pointerId),T={pointerId:mn.pointerId,cell:rn,piece:yn,from:X,moves:Fn,x:mn.clientX,y:mn.clientY,width:vn.width,height:vn.height,grabX:mn.clientX-vn.left,grabY:mn.clientY-vn.top,ghost:null,over:null},window.addEventListener("pointermove",Zn),window.addEventListener("pointerup",Gn),window.addEventListener("pointercancel",Vn),window.addEventListener("blur",Vn)}),rn.onkeydown=mn=>{const vn={ArrowRight:1,ArrowLeft:-1,ArrowDown:8,ArrowUp:-8}[mn.key];if(!vn)return;const Fn=u*8+P,En=Fn+vn;En<0||En>=64||Math.abs(vn)===1&&Math.floor(En/8)!==u||(mn.preventDefault(),Ln.children[En].focus())},Ln.append(rn)}if(Tn.append(Ln),i&&C){const u=R("div",void 0,"chess-overlay chess-promotion"),P=R("div",void 0,"chess-overlay-card");P.append(R("p","Piyonu neye terfi ettireceksin?"));const an=R("div",void 0,"chess-promotion-choices");for(const ln of["q","r","b","n"]){const X=k("",()=>{const{from:yn,to:rn,capture:mn}=i;return i=null,U(yn,rn,ln,mn)},"chess-promotion-choice",!0);X.setAttribute("aria-label",Ee[ln]),X.append(ue({type:ln,color:$})),an.append(X)}P.append(an,k("Vazgeç",()=>{i=null,g()},"chess-button chess-button-quiet")),u.append(P),Tn.append(u)}const pe=Q?`${A}:${d.result}:${d.fen}`:null;if(Q&&h!==pe){const u=R("div",void 0,`chess-overlay chess-result is-${sn}`);u.setAttribute("role","dialog"),u.setAttribute("aria-label",W);const P=R("div",void 0,"chess-overlay-card"),an=R("div",void 0,"chess-result-actions");an.append(k("Tahtaya bak",()=>{h=pe,g()}),k("Odadan ayrıl",y,"chess-button chess-button-primary")),P.append(R("h2",W),R("p",`${b} · ${Math.ceil(_.length/2)} hamle`),an),u.append(P),Tn.append(u)}en.append(Tn,qn(dn)),nn.append(en);const Un=R("aside",void 0,"chess-panel");let Mn="Oyuncular bekleniyor",Nn="";d.status==="waiting"&&(Nn=O!=="player"?"":$?"Rakibin hazır olması bekleniyor.":"Hazır olduğunda oyun başlar."),d.status==="running"&&(Mn=d.check&&C?"Şah!":C?"Sıra sende":$&&O!=="spectator"?"Rakibin düşünüyor":"Maçı izliyorsun",d.check&&!C&&(Nn=`${Wn[d.turn]} şah altında.`)),Q&&(Mn=W,Nn=b);const On=R("div",void 0,`chess-status${d.check&&d.status==="running"?" in-check":""}${sn?` is-${sn}`:""}`);if(On.setAttribute("role","status"),On.append(R("h2",Mn)),tn&&On.append(R("p","Süresiz")),Nn&&On.append(R("p",Nn)),C){const u=l?zn.size?[...zn].join("  ·  "):"Bu taşın geçerli hamlesi yok.":"Taşı sürükle veya seçip işaretli kareye dokun.";On.append(R("p",u,l?"chess-target-list":"chess-tip"))}const Jn=!Q&&ee(d,E);Jn&&On.append(R("p",Jn)),Un.append(On);const Hn=R("ol",void 0,"chess-moves");Hn.setAttribute("aria-label","Hamle geçmişi"),_.length||Hn.append(R("li","Henüz hamle yok","chess-empty"));for(let u=0;u<_.length;u+=2){const P=R("li",void 0,"chess-move-row");P.append(R("span",`${u/2+1}.`,"chess-move-number"));for(const an of _.slice(u,u+2))P.append(R("span",an.san,an===J?"is-latest":""));Hn.append(P)}Un.append(Hn);const Bn=R("div",void 0,"chess-tools");if(Bn.append(k("Tahtayı çevir",()=>{o=!Z,g()},"chess-button",!0)),$&&d.status==="running"&&O==="player"){if(d.drawOffer&&d.drawOffer!==$){const u=R("div",void 0,"chess-offer");u.append(R("strong","Rakibin beraberlik teklif etti"),k("Kabul et",()=>p("accept_draw",{}),"chess-button chess-button-primary"),k("Reddet",()=>p("decline_draw",{}))),On.append(u)}else d.drawOffer===$?On.append(R("p","Beraberlik teklif edildi.")):d.drawOffer===null&&d.declinedOffer!==$&&Bn.append(k("Beraberlik teklif et",()=>p("offer_draw",{})));Bn.append(k(f?"Emin misin? Teslim ol":"Teslim ol",()=>{if(f)return p("resign",{});f=!0,g()},"chess-button chess-button-danger")),f&&Bn.append(k("Vazgeç",()=>{f=!1,g()}))}s&&Bn.append(k("Son hamleyi tekrar gönder",c)),Bn.append(k("Odadan ayrıl",y,"chess-button chess-button-quiet")),Un.append(Bn),nn.append(Un),K.append(nn),n.append(K),Hn.scrollTop=Hn.scrollHeight;const jn=()=>{for(const u of["w","b"]){const P=d.status==="running"&&d.turn===u?Math.max(0,d.deadlineAt-t()):d.remainingMs[u],an=Math.ceil(P/1e3);fn[u].textContent=`${Math.floor(an/60).toString().padStart(2,"0")}:${(an%60).toString().padStart(2,"0")}`,fn[u].classList.toggle("is-low",P<3e4)}};tn||jn();const Qn=!tn&&d.status==="running"?setInterval(jn,250):null;return l&&Ln.querySelector(`[data-square="${l}"]`)?.focus({preventScroll:!0}),()=>{Qn!==null&&clearInterval(Qn),Pn()}}}}const Ie=["Kırmızı","Sarı","Mavi","Siyah"],na=["red","yellow","blue","black"],ea=["♦","▲","■","●"],x=(n,a,t)=>{const r=document.createElement(n);return a&&(r.className=a),t!==void 0&&(r.textContent=t),r};function aa(n,a){const t=new Set(a.map(r=>r.id));return[...n.filter(r=>t.has(r)),...a.filter(r=>!n.includes(r.id)).map(r=>r.id)]}function ta(n,a,t){if(a===t||!n.includes(a))return n;const r=n.filter(y=>y!==a),p=r.indexOf(t);return r.splice(p<0?r.length:p,0,a),r}function Oe({root:n,user:a,onCommand:t,onLeave:r,onRedraw:p,displayName:y,kind:g}){let c=[],l=[],o=[],f={},M=null,w=-1,q=!1,H=()=>{},m=null,i=null,h="",z=!1,S=null,V=0;const k=g==="okey101",U=k?"101 Okey":"Okey";function d(){i=null,h=""}const A=(s,E,G=!1,$="")=>{const C=x("button",`ok-action ${$}`,s);return C.type="button",C.disabled=G,C.onclick=E,C};function O(s={},E={}){H();const G=[];H=()=>{G.splice(0).forEach(e=>e())};const $=String(a().id),C=s.players||[],Z=E.role==="player"?C.indexOf($):-1,dn=Z>=0?E.privateState?.hand||[]:[],wn=M!==E.roomId||w!==s.round||m!==$;wn&&(V++,q=!1),(wn||!dn.length)&&(M=E.roomId,w=s.round,m=$,c=[],o=[],l=[],f={},S=null,d());const _=s.status==="running",xn=_&&Z>=0&&Z===s.turn,un=_&&dn.length?E.rackLayout:null;if(wn&&un){const e=structuredClone(un.initial);c=e.order,l=e.selected,o=e.groups,f=e.as,S=e.drawn??null,i=e.undo?{...e.undo,offer:e.offer}:null}function J(){un?.save(structuredClone({order:c,selected:l,groups:o,as:f,undo:i?{order:i.order,selected:i.selected,groups:i.groups,as:i.as}:void 0})),p()}const zn=s.status==="finished"||s.status==="round_finished",Q=C.some(e=>s.playerConnections?.[e]),hn=xn&&s.phase==="draw"&&!q,sn=xn&&s.phase==="discard"&&!q,W=(s.turn+C.length-1)%C.length,b=s.phase==="draw"?s.discards?.[W]?.at(-1):null,Y=e=>e===$&&Z>=0?"Sen":y(e,E.participants),K=b&&k&&xn?b:null;c.length&&dn.length===c.length+1&&(S=dn.find(e=>!c.includes(e.id))?.id),(!xn||s.phase!=="discard")&&(S=null),(dn.length!==c.length||dn.some(e=>!c.includes(e.id))||i&&i.offer!==K?.id)&&d(),c=aa(c,dn);const nn=K?[...dn,K]:dn;l=l.filter(e=>nn.some(v=>v.id===e)),o=o.filter(e=>e.tiles.every(v=>nn.some(j=>j.id===v.id)));const en=new Set(o.flatMap(e=>e.tiles.map(v=>v.id))),tn=dn.filter(e=>!en.has(e.id)),fn=l.length===1?nn.find(e=>e.id===l[0]):null,qn=K&&en.has(K.id),Tn=o.map(e=>$e(e,nn,s.indicator,g)),Ln=Tn.reduce((e,v)=>e+(v??0),0),T=o.filter(e=>e.kind==="pair").length,In=Z>=0&&s.melds?.find(e=>e.owner===$),Pn=o.length>0&&!Tn.includes(null)&&(!T||T===o.length),Zn=In?In.kind==="pair"==!!T:T?T>=5:Ln>=101||en.size===21,Gn=Pn&&Zn&&dn.length+(qn?1:0)>en.size,Vn=!k&&sn&&Pn&&en.size===14&&dn.length===15,pe=e=>({id:e.id,...re(e,s.indicator)?{as:f[e.id]||{color:0,value:1}}:{}});async function Un(e,v={},j=!1){if(q)return;const I=V;q=!0,J();try{if(await t(e,v),V!==I)return;j?(o=[],l=[],d()):(e==="discard"||e==="extend")&&(l=[],d())}finally{V===I&&(q=!1,J())}}const Mn=(...e)=>{Un(...e).catch(()=>{})};function Nn(e,v,j){if(!In||!j||(j.id===K?.id?!hn:!sn||dn.length<2))return null;const D=he(s.melds[e],v,j,s.indicator);return D&&{index:e,side:v,tile:D}}function On(e,v,j){const I=Nn(e,v,j);I&&(j.id===K?.id?Mn("draw",{source:"discard",extend:I},!0):Mn("extend",I))}const Jn=e=>k&&e&&dn.length>1&&(re(e,s.indicator)||s.melds?.some(v=>he(v,"start",e,s.indicator)||he(v,"end",e,s.indicator)));function Hn(e){!sn||!e||Mn("discard",{tileId:e.id})}function Bn(){h="",l=l.includes(b.id)?l.filter(e=>e!==b.id):[...l,b.id],J()}function jn(e,v=!1){const j=e.displayAs||le(e,s.indicator),I=e.wild??re(e,s.indicator),D=x(v?"button":"span",`tile ok-tile ${na[j.color]||"black"}`);I&&D.classList.add("is-wild"),e.falseJoker&&D.classList.add("is-fake"),l.includes(e.id)&&D.classList.add("selected"),v&&en.has(e.id)&&D.classList.add("is-grouped"),v&&e.id===S&&D.classList.add("just-drawn"),v&&(D.type="button"),D.dataset.tileId=e.id;const kn=`${Ie[j.color]||""} ${j.value}${e.falseJoker?" sahte okey":""}${I?" okey":""}`;return D.setAttribute("aria-label",kn),D.title=kn,D.append(x("span","ok-tile-number",j.value),x("span","ok-tile-seal",e.falseJoker?"Sahte":I?"Okey":ea[j.color])),v&&(D.setAttribute("aria-pressed",String(l.includes(e.id))),D.onclick=()=>{D.dataset.dragged==="true"||q||!_||(en.has(e.id)&&(o=o.filter(F=>!F.tiles.some(pn=>pn.id===e.id)),d()),h="",l=l.includes(e.id)?l.filter(F=>F!==e.id):[...l,e.id],J())},_&&Qn(D,e)),D}function Qn(e,v,j="rack"){e.onpointerdown=I=>{if(I.button!==0||I.isPrimary===!1||q)return;const D=n.getRootNode(),kn=D.host?D:document.body,F=j==="rack"?e:e.firstElementChild;let pn=null,Cn=null;const Kn=I.clientX,B=I.clientY,on=n.querySelector('[data-drop="discard"]'),cn=()=>{document.removeEventListener("pointermove",An),document.removeEventListener("pointerup",_n),document.removeEventListener("pointercancel",gn),window.removeEventListener("blur",gn),pn?.remove(),Cn?.classList.remove("is-drop-target"),on?.classList.remove("drag-penalty"),n.querySelectorAll(".can-drop").forEach(Sn=>Sn.classList.remove("can-drop")),e.classList.remove("is-dragging")},bn=({clientX:Sn,clientY:Yn})=>{const $n=D.elementFromPoint?.(Sn,Yn)?.closest("[data-drop], .rack [data-tile-id]");return!$n||!n.contains($n)?null:$n.dataset.drop?.startsWith("extend:")?$n.classList.contains("can-drop")?$n:null:j!=="rack"?$n.closest(".rack"):$n.dataset.drop==="discard"&&!sn||$n.dataset.drop==="finish"&&(!Vn||en.has(v.id))?null:$n},An=Sn=>{if(Sn.pointerId!==I.pointerId||!pn&&Math.hypot(Sn.clientX-Kn,Sn.clientY-B)<7)return;if(Sn.preventDefault(),!pn){pn=F.cloneNode(!0),pn.className+=" ok-drag-ghost",pn.style.width=`${F.offsetWidth}px`,pn.style.height=`${F.offsetHeight}px`,pn.style.setProperty("--size",`${Math.min(70,F.offsetWidth)}px`),pn.setAttribute("aria-hidden","true"),pn.tabIndex=-1,kn.append(pn),e.classList.add("is-dragging"),e.dataset.dragged="true",j==="rack"&&Jn(v)&&on?.classList.add("drag-penalty");for(const $n of n.querySelectorAll('[data-drop^="extend:"]')){const[,te,ne]=$n.dataset.drop.split(":");Nn(Number(te),ne,v)&&$n.classList.add("can-drop")}}pn.style.left=`${Sn.clientX}px`,pn.style.top=`${Sn.clientY}px`;const Yn=bn(Sn);Yn!==Cn&&(Cn?.classList.remove("is-drop-target"),Cn=Yn,Cn?.classList.add("is-drop-target"))},gn=Sn=>{Sn.pointerId!=null&&Sn.pointerId!==I.pointerId||(cn(),e.dataset.dragged="false")},_n=Sn=>{if(Sn.pointerId!==I.pointerId)return;const Yn=pn&&bn(Sn),$n=Yn?.dataset.drop,te=Yn?.dataset.tileId;if(cn(),!!pn)if($n==="rack"&&j!=="rack")k&&j==="discard"?qn&&Gn?Mn("draw",{source:j,groups:o},!0):!qn&&!l.includes(v.id)?Bn():J():Mn("draw",{source:j});else if($n==="discard")Hn(v);else if($n==="finish")Mn("finish",{tileId:v.id,groups:o},!0);else if($n?.startsWith("extend:")){const[,ne,Ge]=$n.split(":");On(Number(ne),Ge,v)}else if(te||$n==="rack"){const ne=c.indexOf(te);c=ta(c,v.id,ne>c.indexOf(v.id)?c[ne+1]:te),J()}else J()};document.addEventListener("pointermove",An,{passive:!1}),document.addEventListener("pointerup",_n),document.addEventListener("pointercancel",gn),window.addEventListener("blur",gn),I.isTrusted&&e.setPointerCapture?.(I.pointerId),G.push(cn)},e.onkeydown=I=>{if(!I.altKey||!["ArrowLeft","ArrowRight"].includes(I.key))return;I.preventDefault();const D=c.indexOf(v.id),kn=D+(I.key==="ArrowLeft"?-1:1);kn<0||kn>=c.length||([c[D],c[kn]]=[c[kn],c[D]],J(),n.querySelector(`.rack [data-tile-id="${v.id}"]`)?.focus())}}const u=x("section","okey-game");u.dataset.variant=g,u.setAttribute("aria-label",U+" masası");const P=x("div","ok-heading"),an=x("div","ok-identity");an.append(x("h2","",U),x("span","ok-round",_||zn?`El ${(s.round??0)+1}${k?" / 3":""}`:"2–4 kişi"));const ln=x("div",`ok-turn ${xn?"is-yours":""}`),X=zn?s.status==="finished"?"Maç sona erdi":"El sona erdi":_?xn?s.phase==="draw"?"Sıra sende · Taş çek":"Sıra sende · Taş at":`${Y(C[s.turn])} oynuyor`:`${C.length} / 4 oyuncu`;ln.setAttribute("role","status"),ln.append(x("span","ok-status-dot"),x("span","",X));const yn=A("?",()=>{z=!z,J()},!1,"ok-icon");yn.setAttribute("aria-label","Oyun kuralları"),yn.setAttribute("aria-expanded",String(z)),yn.title="Oyun kuralları";const rn=A("×",r,q,"ok-icon ok-leave");if(rn.setAttribute("aria-label","Masadan ayrıl"),rn.title="Masadan ayrıl",P.append(an,ln,yn,rn),u.append(P),z){const e=x("div","ok-instructions");e.append(x("p","",k?"101 puanlık seri veya aynı sayı gruplarıyla ya da 5 çiftle aç. Tek seferde 21 taşı per yaparsan puan sınırı yok. Üç el sonunda en düşük puan kazanır.":"14 taşı seri ve aynı sayı gruplarına ya da 7 çifte ayır. Son taşı atarak eli bitir. Biri sıfıra indiğinde en yüksek puan kazanır."),x("p","","Seri için aynı renkten en az 3 ardışık sayı, aynı sayı için 3 veya 4 farklı renk gerekir. Okey her taşın yerine geçer. Sahte okey yalnızca üzerindeki sayı ve renktir."),x("p","",k?"Atılan taşı almak için onu hemen açacağın gruba ekle veya açtıysan uygun pere işle. İşlenebilir taşı ya da okeyi bitmeden atmak 101 ceza puanı getirir.":"12, 13, 1 ile seri bitebilir. Yedi çiftle bitmek veya okeyi son taş olarak atmak diğer oyuncuların puan kaybını ikiye katlar."),x("p","","Taşları sürükleyerek ya da Alt ve ok tuşlarıyla sırala. Per yapmak için taşları sırayla seç. Bir grubu çözmek için taşına dokun.")),u.append(e)}const mn=s.termination?.reason==="room_inactive"?"Masa hareket olmadığı için kapandı.":ee(s,E.participants);if(mn){const e=x("p","ok-presence-notice",mn);e.setAttribute("role","status"),u.append(e)}const vn=x("div","ok-table");vn.dataset.seats=String(C.length);const Fn=Math.max(0,Z),En=["near","right","far","left"];function Dn(e){const v=C.indexOf(e),j=Y(e),I=x("div","ok-player"+(_&&s.turn===v?" is-active":"")),D=En[((v-Fn)*(C.length===2?2:1)+4)%4];I.dataset.side=D,_&&s.turn===v&&I.setAttribute("aria-current","true");const kn=x("div","ok-player-details"),F=s.scores?.[e]??0,pn=s.handCounts?.[e]??0;I.title=j;const Cn=x("span","ok-initial",Array.from(j)[0]?.toLocaleUpperCase("tr"));if(Cn.setAttribute("aria-hidden","true"),kn.append(x("strong","",j)),_||zn){const B=s.roundScores?.[e],on=x("span","ok-player-score",`${F} puan`);zn&&B!=null?on.append(` (${B>0?"+":""}${B})`):on.append(x("span","ok-score-divider"," · "),x("span","ok-player-count",`${pn} taş`)),kn.append(on)}else kn.append(x("span","ok-player-score","Hazır"));if(I.append(Cn,kn),_&&v!==Z){const B=x("div","ok-closed-rack");B.setAttribute("aria-hidden","true");const on=x("div","ok-rail");on.style.setProperty("--slots",k?"11":"8");for(let cn=0;cn<Math.min(pn,k?22:15);cn++)on.append(x("i"));B.append(on),I.append(B)}const Kn=s.discards?.[v]?.at(-1);if(Kn&&_){const B=x("div","ok-discard-pile");B.title=j+" · Son atılan",B.append(jn(Kn)),I.append(B)}return I}const ae=x("div","ok-players"),Ae=C.filter((e,v)=>!_||v!==Z);if(Ae.forEach(e=>ae.append(Dn(e))),Ae.length&&vn.append(ae),zn){const e=x("div","ok-result");let v=s.roundEnd==="all_pairs"?"Herkes çift açtı":"Ortada taş kalmadı";if(s.termination?v="Maç sonlandırıldı":s.winner&&(v=s.winner===$?"Eli kazandın":`${Y(s.winner)} eli kazandı`),e.append(x("span","",v)),s.matchWinners?.length){const j=s.matchWinners.map(Y).join(", ");e.append(x("strong","",s.matchWinners.length>1?`Beraberlik · ${j}`:s.matchWinners[0]===$?"Maçı kazandın":`${j} maçı kazandı`))}s.status==="round_finished"&&Z>=0&&e.append(A("Sonraki el",()=>Mn("next_round",{},!0),q||Q,"ok-primary")),vn.append(e)}else if(!_||!s.indicator){vn.classList.add("is-waiting");const e=x("div","ok-waiting"),v=x("div","ok-table-mark");v.setAttribute("aria-hidden","true");for(const j of[7,8,9])v.append(jn({color:0,value:j,id:"display-"+j,wild:!1}));e.append(v),E.role==="player"&&Z<0?e.append(A("Hazırım",()=>Mn("ready"),q,"ok-primary")):C.length<2?e.append(x("strong","","Oyuncu bekleniyor"),x("p","","Başlamak için en az 2 kişi gerekiyor. Bir arkadaşın katılınca taşları dağıtabilirsin.")):Z>=0?e.append(A("Oyunu başlat",()=>Mn("start"),q||Q,"ok-primary"),x("p","",Q?"Oyuncuların yeniden bağlanması bekleniyor.":C.length===4?"Masa dolu. Taşları dağıtabilirsin.":`${C.length} kişiyle hemen başlayabilirsin. Dördüncü oyuncu katılırsa oyun otomatik başlar.`)):e.append(x("strong","","Oyuncuların başlatması bekleniyor")),vn.append(e)}else{const e=x("div","ok-center"),v=x("div","ok-indicator");v.append(jn(s.indicator),x("small","","Gösterge"));const j=x("div","ok-indicator");j.append(jn({id:"wild",color:s.indicator.color,value:s.indicator.value%13+1,wild:!0}),x("small","","Okey"));const I=s.stock===0,D=A("",()=>{D.dataset.dragged!=="true"&&Mn("draw",{source:"stock"})},!hn,"ok-stock");D.setAttribute("aria-label",I?"Çekmeden eli kapat":"Ortadan çek");const kn=x("span","ok-tile-back"+(I?" is-empty":""),String(s.stock??0));if(D.append(kn,x("small","",I?"Eli kapat":hn?"Taş çek":"Kalan taş")),hn&&!I&&Qn(D,null,"stock"),e.append(v,j,x("i","ok-divider"),D),b){const F=A("",()=>{F.dataset.dragged!=="true"&&(k&&!qn?Bn():Mn("draw",{source:"discard",...k?{groups:o}:{}},k))},!hn||qn&&!Gn,"ok-previous-tile");F.setAttribute("aria-label","Atılanı al"),K&&F.setAttribute("aria-pressed",String(l.includes(K.id)||!!qn)),F.append(jn(b),x("small","",k&&hn?"Pere ekle":"Atılanı al")),F.disabled||Qn(F,b,"discard"),e.append(F)}if(Z>=0){const F=A("",()=>Hn(fn),!sn,"ok-discard-zone");F.dataset.drop="discard",F.setAttribute("aria-label","Taş at"),F.title="Taşı buraya sürükle veya seçip dokun",F.append(x("span","ok-discard-outline","↓"),x("small","","Taş at")),sn&&Jn(fn)&&F.classList.add("is-penalty"),e.append(F)}vn.append(e)}u.append(vn);const Se=s.winningMelds?.length?s.winningMelds:s.melds;if(Se?.length){const e=x("section","ok-open-melds");e.append(x("h3","",s.winningMelds?.length?"Kazanan el":In?"Açılan perler · İşlemek için taş seç":"Açılan perler"));const v=x("div","ok-meld-rows");Se.forEach((j,I)=>{const D=x("div","ok-meld");j.owner&&(D.title=Y(j.owner));const kn=F=>{if(!In||!_||j.kind==="pair")return;const pn=Nn(I,F,fn),Cn=A("＋",()=>On(I,F,fn),!pn,"ok-extend");Cn.dataset.drop=`extend:${I}:${F}`,Cn.setAttribute("aria-label",`${I+1}. perin ${F==="start"?"başına":"sonuna"} işle`),D.append(Cn)};kn("start"),j.tiles.forEach(F=>D.append(jn(F))),kn("end"),v.append(D)}),e.append(v),u.append(e)}if(Z>=0&&_&&dn.length){let kn=function(B){const on=K&&(l.includes(K.id)||qn),cn=Ve(on?nn:dn,s.indicator,g,B,!!on||xn&&s.phase==="discard",on?K.id:null);if(!cn.length)h=on?"Atılan taşla geçerli grup bulunamadı.":B?"Çift bulunamadı.":"Geçerli per bulunamadı.";else{i={order:[...c],groups:o,selected:l,as:{...f},offer:K?.id},l=[],o=cn,h="";const bn=cn.flatMap(An=>An.tiles.map(gn=>gn.id)).filter(An=>An!==K?.id);c=[...bn,...c.filter(An=>!bn.includes(An))]}J()};const e=x("section","ok-rack-section");e.style.setProperty("--rack-columns",k?"11":"8");const v=x("div","ok-rack-tools"),j=tn.reduce((B,on)=>B+(k&&re(on,s.indicator)?101:le(on,s.indicator).value),0),I=x("div","ok-rack-count");I.setAttribute("role","status"),I.append(x("strong","",T?`${T} çift · ${Ln} puan`:`Per toplamı ${Ln}`),x("span","",`${o.length?"Kalan ":""}${tn.length} taş · ${j} puan`)),v.append(Dn($),I),s.penalties?.[$]&&v.append(x("span","ok-penalties",`+${s.penalties[$]} ceza`));const D=x("div","ok-auto-tools");D.append(A("Seri diz",()=>kn(!1),q||!_,"ok-arrange"),A("Çift diz",()=>kn(!0),q||!_,"ok-arrange")),i&&D.append(A("Geri al",()=>{c=i.order,o=i.groups,l=i.selected,f=i.as,d(),J()},q,"ok-quiet")),o.length&&D.append(A("Tümünü çöz",()=>{o=[],l=[],d(),J()},q,"ok-quiet"));const F=x("div","ok-sort-tools");for(const[B,on]of[["Renge diz",!1],["Sayıya diz",!0]])F.append(A(B,()=>{c=[...dn].sort((cn,bn)=>{const An=le(cn,s.indicator),gn=le(bn,s.indicator);return on?An.value-gn.value||An.color-gn.color:An.color-gn.color||An.value-gn.value}).map(cn=>cn.id),J()},q,"ok-quiet"));D.prepend(F),v.append(D),e.append(v);const pn=x("div","rack ok-rack");pn.dataset.drop="rack",pn.setAttribute("aria-label","Taş ıstakası");for(const B of c)pn.append(jn(dn.find(on=>on.id===B),!0));pn.title="Taşları sürükleyerek diz. Per oluşturmak için taşları sırayla seç.",e.append(pn);const Cn=h||(hn&&K&&(l.includes(K.id)||qn)?In?"Atılan taşı yeni bir grupta aç veya uygun pere işle.":"Atılan taşı açacağın gruba ekle.":sn&&Jn(fn)?"Bu taşı atarsan 101 ceza puanı alırsın.":hn&&s.stock===0?"Ortada taş kalmadı. Atılanı alabilir ya da eli kapatabilirsin.":"");if(Cn){const B=x("p","ok-rack-hint",Cn);B.setAttribute("role","status"),e.append(B)}if(Vn){const B=A("Eli bitir",()=>Mn("finish",{tileId:tn[0].id,groups:o},!0),!1,"ok-primary ok-finish");B.dataset.drop="finish",e.append(B)}if(k&&o.length){const B=qn?A("Atılanı al ve aç",()=>Mn("draw",{source:"discard",groups:o},!0),!hn||!Gn,"ok-primary"):A("Perleri aç",()=>Mn("meld",{groups:o},!0),!sn||!Gn,"ok-primary");e.append(B)}const Kn=x("div","ok-selection-tools");Kn.append(x("span","",`${l.length} taş seçili`));for(const[B,on]of[["run","Seri yap"],["set","Aynı sayı"],["pair","Çift yap"]]){const cn={kind:B,tiles:l.map(An=>pe(nn.find(gn=>gn.id===An)))},bn=(In||o.length)&&B==="pair"!=(In?In.kind==="pair":!!T);Kn.append(A(on,()=>{h="",o.push(cn),l=[],J()},q||!!bn||$e(cn,nn,s.indicator,g)==null))}l.length&&Kn.append(A("Seçimi kaldır",()=>{l=[],J()},q,"ok-quiet")),l.length&&e.append(Kn);for(const B of l){const on=nn.find(bn=>bn.id===B);if(!on||!re(on,s.indicator))continue;const cn=x("div","ok-joker-picker");cn.append(x("span","","Okey yerine"));for(const[bn,An]of[["color",Ie],["value",Array.from({length:13},(gn,_n)=>String(_n+1))]]){const gn=x("select");gn.setAttribute("aria-label",bn==="color"?"Okeyin temsil ettiği renk":"Okeyin temsil ettiği sayı"),An.forEach((_n,Sn)=>{const Yn=x("option","",_n);Yn.value=String(bn==="color"?Sn:Sn+1),gn.append(Yn)}),gn.value=String(f[B]?.[bn]??(bn==="color"?0:1)),gn.onchange=()=>{f[B]={color:0,value:1,...f[B],[bn]:Number(gn.value)},J()},cn.append(gn)}e.append(cn)}if(o.length){const B=x("div","ok-draft-tray");o.forEach((on,cn)=>{const bn=x("div","ok-meld ok-draft");bn.append(x("span","ok-meld-points",Tn[cn]==null?"Geçersiz":String(Tn[cn]))),on.tiles.forEach(gn=>bn.append(jn({...nn.find(_n=>_n.id===gn.id),...gn.as?{displayAs:gn.as}:{}})));const An=A("×",()=>{o.splice(cn,1),h="",J()},q,"ok-remove");An.setAttribute("aria-label",`${cn+1}. per taslağını çöz`),bn.append(An),B.append(bn)}),e.append(B),Pn||e.append(x("p","ok-rack-hint",Tn.includes(null)?"Geçersiz grupları çöz ve taş sırasını kontrol et.":"Çiftler ve diğer perler birlikte açılamaz.")),k&&(Pn&&!Zn?e.append(x("p","ok-rack-hint",In?"Açtığın türde devam et.":T?"İlk açılış için 5 çift gerekiyor.":"İlk açılış için 101 puan gerekiyor.")):Pn&&Zn&&!Gn&&sn&&e.append(x("p","ok-rack-hint","Son hamle için atacak bir taş bırak.")))}!k&&(E.privateState.canShowIndicator??dn.some(B=>B.color===s.indicator?.color&&B.value===s.indicator?.value))&&e.append(A("Göstergeyi göster",()=>Mn("show_indicator"),q,"ok-quiet ok-indicator-action")),u.append(e)}else E.role!=="player"&&u.append(x("p","ok-spectator","İzleyici modundasın. Oyuncuların ıstakaları gizlidir."));E.retryCommand&&u.append(A("Bağlantı sonrası hamleyi tekrar dene",E.onRetry,q,"ok-quiet"));const fe=n.getRootNode().activeElement,Me=!wn&&fe?.matches(".rack .tile:focus-visible")&&n.contains(fe)?fe.dataset.tileId:null,de=!wn&&n.querySelector(".ok-meld-rows"),me=u.querySelector(".ok-meld-rows"),Ke=de?.scrollTop,Xe=de?Array.from(de.children,e=>e.scrollLeft):[];return n.replaceChildren(u),me&&de&&(me.scrollTop=Ke,Array.from(me.children).forEach((e,v)=>{e.scrollLeft=Xe[v]||0})),Me&&Array.from(u.querySelectorAll(".rack .tile")).find(e=>e.dataset.tileId===Me)?.focus({preventScroll:!0}),H}return{render:O,dispose:()=>{V++,q=!1,H()}}}const N=(n,a,t)=>{const r=document.createElement(n);return r.className=a,t!==void 0&&(r.textContent=t),r},ze=(n,a,t="")=>{const r=N("button",`tv-action ${t}`,n);return r.type="button",r.onclick=a,r},ge=["Krem","Lacivert"],je=n=>n==="bar"?"Kırık":n==="off"?"Topla":String(n),ye=n=>`${je(n.from)} → ${je(n.to)}${n.hit?" ×":""}`,Ye=n=>N("i",`tv-checker tv-color-${n}`);function oe(n,a=!1){const t=[[],[5],[3,7],[3,5,7],[1,3,7,9],[1,3,5,7,9],[1,3,4,6,7,9]],r=N("span",`tv-die${a?" tv-spent":""}`);r.setAttribute("role","img"),r.setAttribute("aria-label",`${n}${a?", oynandı":""}`);for(const p of t[n]){const y=N("i","tv-pip");y.style.gridArea=`${Math.ceil(p/3)} / ${(p-1)%3+1}`,r.append(y)}return r}function De(n,a,t){const r=n.status==="running"&&n.turn===a,p=N("div",`tv-player${r?" tv-active":""}`),y=Ye(a);y.setAttribute("role","img"),y.setAttribute("aria-label",ge[a]),p.append(y,N("strong","tv-name",t)),r&&p.append(N("span","tv-turn","Sırada"));const g=N("span","tv-counts");return g.append(N("span","",`Kırık ${n.bar[a]}`),N("span","",`Toplanan ${n.off[a]}/15`)),p.append(g),p}function ra(n,a,t,r,p,y,g,c){const l=new Set(t.map(m=>m.from));let o=l.has(r)?r:null,f=null,M=!1;function w(m,i=!1){o=m,p(m);const h=t.filter(z=>z.from===o);for(const[z,S]of a){const V=h.filter(O=>O.to===z),k=o===z,U=l.has(z);S.disabled=!U&&!V.length,S.classList.toggle("tv-source",U),S.classList.toggle("tv-selected",k),S.classList.toggle("tv-target",!!V.length),S.classList.toggle("tv-hit",!!V[0]?.hit),S.setAttribute("aria-pressed",String(k));const d=S.querySelector(".tv-destination");d.textContent=V.map(O=>O.die).join("/");const A=V.length?` · ${d.textContent} ile ${V[0].hit?"kır":z==="off"?"topla":"ilerle"}`:"";S.setAttribute("aria-label",S.dataset.label+A)}if(!i)if(c.replaceChildren(),h.length){g.textContent=h.every(z=>z.to==="off")?"Zarı seç veya pulu toplama haznesine bırak.":"İşaretli bir haneye dokun veya hamleni seç.";for(const z of h){const S=ze(ye(z),()=>y(z),"tv-choice");S.prepend(oe(z.die)),S.setAttribute("aria-label",`${z.die} ile ${ye(z)}${z.hit?" pul kır":""}`),c.append(S)}}else t.length&&(g.textContent=l.has("bar")?"Önce ortadaki kırık pulunu oyuna sok.":"Halkalı bir pulu sürükle veya seçip gideceği haneye dokun.")}function q(m){for(const[i,h]of a){if(!h.classList.contains("tv-target"))continue;const z=h.getBoundingClientRect();if(m.clientX>=z.left&&m.clientX<z.right&&m.clientY>=z.top&&m.clientY<z.bottom)return i}return null}function H(m){const i=t.filter(h=>h.from===o&&h.to===m).sort((h,z)=>h.die-z.die)[0];i?y(i):l.has(m)&&w(o===m?null:m)}for(const[m,i]of a)i.onclick=h=>{h.detail&&(M||h.pointerType==="touch")||H(m)},i.onpointerdown=h=>{if(h.button!==0||h.isPrimary===!1||f||i.disabled)return;const z=l.has(m)&&!i.classList.contains("tv-target"),{clientX:S,clientY:V,pointerId:k}=h,U=h.pointerType==="touch"?9:5,d=o;let A,O;function s(){f=null,window.removeEventListener("pointermove",G),window.removeEventListener("pointerup",$),window.removeEventListener("pointercancel",E),window.removeEventListener("blur",E),i.removeEventListener("lostpointercapture",E),i.hasPointerCapture?.(k)&&i.releasePointerCapture(k),i.classList.remove("tv-lifted"),O?.classList.remove("tv-hover"),A?.remove()}function E(C){C?.pointerId!=null&&C.pointerId!==k||(s(),A&&w(d))}function G(C){if(!z||C.pointerId!==k||!A&&Math.hypot(C.clientX-S,C.clientY-V)<U)return;A||(w(m,!0),A=i.querySelector(".tv-checker").cloneNode(!1),A.classList.add("tv-ghost"),n.append(A),i.classList.add("tv-lifted"));const Z=n.getBoundingClientRect();A.style.left=`${(C.clientX-Z.left)/Z.width*100}%`,A.style.top=`${(C.clientY-Z.top)/Z.height*100}%`,O?.classList.remove("tv-hover"),O=a.get(q(C)),O?.classList.add("tv-hover")}function $(C){if(C.pointerId!==k)return;if(s(),!A){h.pointerType==="touch"&&(M=!0,Math.hypot(C.clientX-S,C.clientY-V)<U&&H(m));return}M=!0;const Z=q(C);Z!==null?H(Z):w(d)}f=s,h.isTrusted&&i.setPointerCapture?.(k),i.addEventListener("lostpointercapture",E),window.addEventListener("pointermove",G),window.addEventListener("pointerup",$),window.addEventListener("pointercancel",E),window.addEventListener("blur",E)};return n.addEventListener("pointerdown",()=>{M=!1},!0),n.onkeydown=m=>{m.key==="Escape"&&(f||o!==null)&&(f?.(),w(null),m.stopPropagation())},w(o),()=>f?.()}function ia(n,a){const t=N("div",`tv-board${a?" tv-flipped":""}`);t.setAttribute("role","group"),t.setAttribute("aria-label","Tavla tahtası");const r=new Map,p=N("div","tv-field");t.append(p);const y=n.moves?.at(-1)||n.lastTurn?.moves.at(-1);for(let g=0;g<2;g++){const c=g===1?a:1-a;for(let l=0;l<14;l++){const o=l-a,f=o===6,M=o===(a?-1:13),w=o>6?o-1:o,q=a?g?24-w:1+w:g?12-w:13+w,H=f?"bar":M?"off":q,m=f?n.bar[c]:M?n.off[c]:Math.abs(n.points[q-1]),i=f||M?c:n.points[q-1]>0?0:1,h=ze("",null,`tv-cell tv-${f?"bar":M?"tray":"point"} tv-row-${g}`);h.style.gridArea=`${g?3:1} / ${l+1}`,h.dataset.point=String(H),h.disabled=!0,f||M?(h.dataset.side=String(c),h.dataset.label=`${ge[c]} · ${f?"Kırık":"Toplanan"} ${m}`,h.append(N("span","tv-coordinate",f?"×":String(m)))):(h.dataset.label=`${H}. hane · ${m?m+" "+ge[i]+" pul":"Boş"}`,q%2===0&&h.classList.add("tv-even"),H===y?.to&&h.classList.add("tv-arrival"),h.append(N("span","tv-coordinate",String(H)))),h.setAttribute("aria-label",h.dataset.label);const z=N("span","tv-stack");z.setAttribute("aria-hidden","true");for(let S=0;S<Math.min(m,M?15:5);S++)z.append(Ye(i));m>5&&!M&&(z.lastChild.textContent=String(m)),h.append(z,N("span","tv-destination")),(!(M||f)||c===a)&&r.set(H,h),p.append(h)}}return{board:t,cells:r}}function oa(n){const a=N("div","tv-dice"),t=n.dice,r=t[0]===t[1]?Array(4).fill(t[0]):t;r.length===4&&a.classList.add("tv-double");const p=n.remaining.slice();for(const y of r){const g=p.indexOf(y);g!==-1&&p.splice(g,1),a.append(oe(y,g===-1))}return a}function sa(n,a){const t=N("div","tv-recap"),r=N("span","tv-recap-heading",`Son tur · ${a}`),p=N("div","tv-recap-plays");for(const y of n.dice)p.append(oe(y));n.moves.length||p.append(N("strong","","Gele"));for(const y of n.moves)p.append(N("span","",ye(y)));return t.append(r,p),t}function pa(n,a,t){return[n.winner?n.winner===a?"Kazandın":`${t(n.winner)} kazandı`:"Maç sona erdi",{resignation:"Oyuncu teslim oldu.",normal:"15 pul toplandı · 1 puan",mars:"Mars · 2 puan",kara_mars:"Kara mars · 3 puan"}[n.result]||""]}function da(){const n=N("details","tv-rules");n.append(N("summary","","Nasıl oynanır?"));for(const a of["Açılışta iki oyuncu için birer zar atılır. Büyük atan bu iki zarı oynar.","Krem pullar 24’ten 1’e, lacivert pullar 1’den 24’e gider. Her zar bir hamledir. Çift atarsan dört hamlen olur.","Kendi puluna, boş haneye veya rakibin tek puluna gidebilirsin. Tek pulu kırarsın. Kırığın varsa önce onu sok.","Mümkün olduğunca çok zar kullan. İkisinden yalnız birini oynayabiliyorsan büyüğünü kullan. Gelede sıra kendiliğinden geçer.","Tüm pulların son altı hanendeyse toplayabilirsin. Zar en uzaktaki pulun mesafesini aşarsa o pulu toplayabilirsin.","İlk 15 pulu toplayan kazanır. Rakip henüz pul toplamamışsa mars, ayrıca kırığı veya senin iç sahanda pulu varsa kara mars olur."])n.append(N("p","",a));return n}function la({root:n,user:a,displayName:t,onCommand:r,onRedraw:p,onLeave:y}){let g=()=>{},c=null,l=null,o=null,f=null,M=!1,w="",q="";function H(m,i={}){g(),g=()=>{};const h=String(a().id),z=JSON.stringify([i.roomId,i.role,h]);if(l!==z&&(l=z,c=o=f=null,M=!1,w=q=""),!m?.points)return n.replaceChildren(N("p","tv-loading","Masa hazırlanıyor…")),g;const S=i.role==="player"?m.players.indexOf(h):-1,V=S<0?0:S,k=m.status==="running",U=k&&S===m.turn,d=W=>W===h?"Sen":W?t(W,i.participants):"Oyuncu bekleniyor",A=W=>d(m.players[W]),O=N("section","tv-game");O.setAttribute("aria-label","Tavla masası");const s=N("div","tv-tools"),E=N("h2","tv-title","Tavla"),G=oe(5);G.setAttribute("aria-hidden","true"),E.prepend(G),i.role==="spectator"&&E.append(N("span","tv-mode","İzleyici")),s.append(E),O.append(s);const $=N("div","tv-layout"),C=N("div","tv-playing"),{board:Z,cells:dn}=ia(m,V);C.append(De(m,1-V,A(1-V)),Z,De(m,V,A(V)));const wn=N("div","tv-panel"),_=N("div","tv-current"),xn=N("strong","tv-status"),un=N("p","tv-hint"),J=N("div","tv-shortcuts");_.setAttribute("role","status"),_.append(xn,un),wn.append(_),(!k||S<0)&&(f=null);async function zn(W,b={}){if(c||i.retryCommand||l!==z)return;const Y={};c=Y,f=o=null,w="",p();try{await r(W,b)}catch{Y===c&&(w="İşlem tamamlanamadı. Masadaki son durumu kontrol et.")}finally{Y===c&&(c=null,l===z&&p())}}const Q=(W,b,Y)=>{const K=ze(W,b,Y);return K.disabled=!!c,K};if(f?(s.append(N("span","tv-warning",f==="leave"?"Masadan ayrılınca maçı kaybedersin.":"Teslim olmak istiyor musun?")),s.append(Q("Vazgeç",()=>{f=null,p()})),s.append(Q(f==="leave"?"Ayrıl":"Teslim ol",()=>f==="leave"?y():zn("resign"),"tv-danger"))):(k&&S>=0&&!i.retryCommand&&s.append(Q("Pes et",()=>{f="resign",p()},"tv-quiet")),s.append(Q("Ayrıl",()=>{k&&S>=0?(f="leave",p()):y()}))),m.status==="waiting")xn.textContent="Rakip bekleniyor",un.textContent="İkinci oyuncu katılınca açılış zarları atılacak.",i.role==="player"&&S<0&&!i.retryCommand&&wn.append(Q("Masaya otur",()=>zn("ready"),"tv-primary"));else if(k)if(xn.textContent=U?"Sıra sende":`Sıra ${ge[m.turn].toLocaleLowerCase("tr")} pullarda`,U&&xn.classList.add("tv-your-turn"),m.phase==="roll"){if(un.textContent=m.lastTurn?.moves.length?U?"Yeni tur için zarları at.":"Zar bekleniyor.":"Gele geldi. Sıra değişti.",U&&!i.retryCommand){const W=Q("Zar at",()=>zn("roll"),"tv-primary"),b=oe(3);b.setAttribute("aria-hidden","true"),W.prepend(b),wn.append(W)}q=""}else{const W=oa(m),b=JSON.stringify([m.turn,m.dice]);q!==b&&W.classList.add("tv-new-roll"),q=b,wn.append(W),un.textContent=`${m.remaining.length} zar kaldı.`,m.lastTurn||wn.append(N("p","tv-opening",`Açılış · Krem ${m.dice[0]}, Lacivert ${m.dice[1]}`))}else{const[W,b]=pa(m,h,d);xn.textContent=W,un.textContent=b}wn.append(J),m.lastTurn&&wn.append(sa(m.lastTurn,A(m.lastTurn.turn)));const hn=da();hn.open=M,hn.ontoggle=()=>{O.parentNode===n&&(M=hn.open)},wn.append(hn);const sn=m.termination?.reason==="room_inactive"?"Masa uzun süre boş kaldığı için maç sona erdi.":ee(m,i.participants);if(sn||w){const W=N("p","tv-notice",sn||w);W.setAttribute("role","alert"),O.append(W)}return i.retryCommand&&i.onRetry&&O.append(Q("Bağlantı sonrası tekrar dene",i.onRetry,"tv-retry")),c&&(O.setAttribute("aria-busy","true"),un.textContent="İşlem bekleniyor…"),$.append(C,wn),O.append($),g=ra(Z,dn,U&&!c&&!f&&!i.retryCommand?m.legalMoves:[],o,W=>{o=W},({from:W,to:b,die:Y})=>zn("move",{from:W,to:b,die:Y}),un,J),n.replaceChildren(O),g}return{render:H,dispose:()=>{g(),c=l=null}}}const se=[{name:"Turkuaz",tone:"#39d7c6",shape:"M3 11q3-4 7 0t7 0 7 0q2 2 5 0M3 17q3-4 7 0t7 0 7 0q2 2 5 0M3 23q3-4 7 0t7 0 7 0q2 2 5 0"},{name:"Mercan",tone:"#ff7867",shape:"M16 28 5 17C-3 8 9 1 16 9 23 1 35 8 27 17Z"},{name:"Altın",tone:"#ffd36a",shape:"M23 16a7 7 0 1 1-14 0 7 7 0 0 1 14 0ZM16 2v3m0 22v3M2 16h3m22 0h3M6 6l2 2m16 16 2 2M6 26l2-2M24 8l2-2"},{name:"Mor",tone:"#b59aff",shape:"M16 2 20 11 30 12 22 19 24 29 16 24 8 29 10 19 2 12 12 11Z"},{name:"Mavi",tone:"#66b4ff",shape:"M28 20A12 12 0 0 1 12 4a12.5 12.5 0 1 0 16 16ZM23 3v10m-5-5h10"}],ca={close:"M8 8l16 16M24 8 8 24",help:"M28 16a12 12 0 1 1-24 0 12 12 0 0 1 24 0ZM12 12a4 4 0 1 1 6 4l-2 1v1m0 4v.1",cards:"M11 6h15v20H11zM6 22 4 8l3-.5",reverse:"M3 10h25l-6-6M29 22H4l6 6",skip:"M5 6 18 16 5 26zM23 6v20",order:"M5 14a11 11 0 1 1 1 8M12 11l-7 4-3-8",check:"M5 17l7 6L27 8",star:"M16 2Q14 14 2 16Q14 18 16 30Q18 18 30 16Q18 14 16 2Z"};function L(n,a,t){const r=document.createElement(n);return r.className=a,t!==void 0&&(r.textContent=t),r}function Rn(n,a,t,r=!1){const p=L("button",a,n);return p.type="button",p.onclick=t,p.disabled=r,p}function Xn(n){const a="http://www.w3.org/2000/svg",t=document.createElementNS(a,"svg"),r=document.createElementNS(a,"path");return t.setAttribute("viewBox","0 0 32 32"),t.setAttribute("aria-hidden","true"),t.classList.add("rr-icon"),r.setAttribute("d",typeof n=="number"?se[n].shape:ca[n]),r.setAttribute("fill","none"),r.setAttribute("stroke","currentColor"),r.setAttribute("stroke-width","2.9"),r.setAttribute("stroke-linecap","round"),r.setAttribute("stroke-linejoin","round"),t.append(r),t}function ua(){const n=L("span","rr-badge");return n.setAttribute("aria-hidden","true"),n.append(L("i",""),L("i",""),L("i","","1")),n}const xe=(n,a)=>n.color===a.lastCard.color||n.value===a.lastCard.value,qe=(n,a)=>a.phase==="play"&&n.value===a.lastCard.value;function ve(n){const a=n.value===4?", yön değiştirir":n.value===8?", sıradakini atlar":"";return se[n.color].name+" "+n.value+a}function ke(n){const a=L("span","rr-face");a.setAttribute("aria-hidden","true"),a.style.setProperty("--rr-tone",se[n.color].tone);const t=L("span","rr-corner",String(n.value)),r=L("span","rr-value",String(n.value)),p=Xn(n.color);if(p.classList.add("rr-stamp"),a.append(t,p,r),n.value===4||n.value===8){const y=L("span","rr-effect");y.append(Xn(n.value===4?"reverse":"skip"),L("span","",n.value===4?"Çevir":"Atla")),a.append(y)}else a.append(L("span","rr-print",se[n.color].name));return a}function Re(){const n=L("span","rr-back");return n.setAttribute("aria-hidden","true"),n.append(Xn("star")),n}function Ne(){const n=L("strong","rr-warning","Son kart!");return n.setAttribute("role","status"),n}function He(n,a){const t=Array(4).fill(null),r=y=>n.length===2?y*2:y,p=Math.max(0,r(n.indexOf(a)));return n.forEach((y,g)=>{t[(r(g)-p+4)%4]=y}),t}function ga(n,a,t){const r=L("div","rr-rivals"),p=He(n.players,a);for(const[y,g]of p.entries()){if(!g||g===a)continue;const c=n.handCounts[g],l=n.status==="running"&&n.players[n.turn]===g,o=L("div","rr-seat");o.dataset.side=String(y),l&&o.setAttribute("aria-current","true");const f=L("div","rr-details"),M=L("span","rr-name",t(g));M.title=t(g);const w=L("span","rr-count",String(c));w.setAttribute("aria-label",c+" kart"),w.prepend(Xn("cards")),f.append(M,c===1&&n.status==="running"?Ne():w);const q=L("div","rr-fan-space"),H=L("div","rr-fan"),m=Math.min(c,6);for(let i=0;i<m;i++){const h=Re(),z=i-(m-1)/2;h.style.transform="translateY("+z*z*1.65+"%) rotate("+z*6+"deg)",H.append(h)}q.append(H),o.append(f,q),r.append(o)}return r}function fa(n,a,t,r,p,y){if(n.status==="finished"){const f=n.winner?n.winner===a?"Kazandın!":t(n.winner)+" kazandı":n.termination?"Oyun kapandı":"Berabere";return n.termination?[f,n.termination.reason==="room_inactive"?"Masaya kimse katılmadı.":ee(n,y)]:[f,n.endReason==="blocked"?n.winner?"Deste bitti. En az kartı olan kazandı.":"Deste bitti. En az kart birden fazla oyuncuda.":"Son kart oynandı."]}const g=n.players[n.turn],c=n.phase==="duet",l=n.lastCard,o=se[l.color].name+" veya "+l.value;return g!==a?[t(g)+(c?" düet yapıyor":" oynuyor"),o+" oynanabilir."]:c?["Düet!",p?"Bir kart daha oyna veya pas geç.":"Eşleşme yok. Pas geç."]:r?["Sıra sende","Eşleşme yok. Bir kart çek."]:["Sıra sende",o+" oyna."]}function ma(n,a,t){if(t)return"Son kartını oyna ve kazan.";const r=n.value===4?"Yön değişir":n.value===8?"Sıradaki atlanır":"",p=qe(n,a)?"Düet hakkı kazanırsın":"";return[r,p].filter(Boolean).join(" · ")||ve(n)+" oynanır."}function ha(n,a,t,r,p,y){const g=t?.value===4?-a.direction:a.direction,c=Xn("order");if(g===-1&&c.classList.add("rr-reversed"),n.setAttribute("aria-label",g===-1?"Saat yönü":"Saat yönünün tersi"),n.replaceChildren(c),a.status!=="running")return;if(t&&y){n.append(L("strong","rr-caption","Son kart!"));return}const l=a.players.length,o=a.skip||t?.value===8,f=(a.turn+(o?2:1)*g+l)%l,M=t&&qe(t,a),w=M?r:a.players[f];n.append(L("span","rr-caption",M?"Düet":"Sırada"),L("strong","rr-name",w===r?"Sen":p(w)))}function xa(){const n=L("ol","rr-help");for(const a of["Herkes 6 kart alır. Tek kartın kalınca masada “Son kart!” uyarısı görünür. Elini ilk bitiren kazanır.","Açık kartla aynı renkte veya aynı sayıda bir kart seçip oyna ya da masaya sürükle. Uygun kart yoksa bir kart çek. Sıra geçer.","Aynı sayıyı oynarsan Düet hakkı kazanırsın. Bir uygun kart daha oynayabilir veya pas geçebilirsin. İkinci kart yeni bir Düet başlatmaz.","4 yönü çevirir. 8 sıradaki oyuncuyu atlar. Bir Düette iki kez 8 oynasan da tek oyuncu atlanır. İki kişilik masada 8 oynarsan sıra sana döner.","Deste biterse oynayamayanlar atlanır. Kimse oynayamazsa en az kartı olan kazanır."])n.append(L("li","",a));return n}function ka(n,a,t,r){let p=null;const y=n.ownerDocument.defaultView,g=o=>{const f=a.getBoundingClientRect();return o.clientX>=f.left&&o.clientX<=f.right&&o.clientY>=f.top&&o.clientY<=f.bottom};function c(){if(!p)return!1;const{source:o,ghost:f,pointer:M}=p;return p=null,f?.remove(),f&&r(null),o.classList.remove("rr-dragging"),a.classList.remove("rr-dropping"),o.hasPointerCapture?.(M)&&o.releasePointerCapture(M),y.removeEventListener("blur",c),!0}function l(o,f){let M=!1;o.onclick=w=>{(!M||!w.detail)&&t(f,!1),M=!1},o.onpointerdown=w=>{p||w.button!==0||w.isPrimary===!1||(M=!1,p={source:o,x:w.clientX,y:w.clientY,pointer:w.pointerId},o.setPointerCapture?.(w.pointerId),y.addEventListener("blur",c))},o.onpointermove=w=>{if(p?.pointer!==w.pointerId||p?.source!==o)return;if(!p.ghost){if(Math.hypot(w.clientX-p.x,w.clientY-p.y)<7)return;M=!0;const m=o.querySelector(".rr-face").cloneNode(!0);m.classList.add("rr-ghost"),m.style.width=o.offsetWidth+"px",n.append(m),o.classList.add("rr-dragging"),p.ghost=m,r(f)}const q=n.getBoundingClientRect(),H=q.width?n.offsetWidth/q.width:1;p.ghost.style.left=(w.clientX-q.left)*H+"px",p.ghost.style.top=(w.clientY-q.top)*H+"px",a.classList.toggle("rr-dropping",g(w))},o.onpointerup=w=>{if(p?.pointer!==w.pointerId||p?.source!==o)return;const q=p.ghost&&g(w);c(),q&&t(f,!0)},o.onlostpointercapture=o.onpointercancel=w=>{p?.pointer===w.pointerId&&c()}}return{bind:l,cancel:c}}function ba({root:n,user:a,displayName:t,onCommand:r,onLeave:p,onRedraw:y}){let g=null,c=null,l=null,o=null,f=null,M=!1,w="",q=()=>{},H=null;function m(i={},h={}){q();const z=String(a().id),S=h.role+"/"+z,V=b=>t(b,h.participants)||"Oyuncu";(g!==h.roomId||c!==S)&&(g=h.roomId,c=S,M=!1,f=null,w="",o=null);const k=h.role==="player"&&i.players?.includes(z),U=k&&i.status!=="waiting"?h.privateState?.hand||[]:[],d=k&&i.status==="running"&&i.players[i.turn]===z,A=d?U.filter(b=>xe(b,i)).length:0,O=d&&i.phase==="play"&&U.length>0&&!A&&i.stock>0,s=!!f||!!h.retryCommand,E=[i.status,i.lastCard?.id,i.turn,i.phase,i.stock].join("/");E!==l&&(o=null,w="",l=E);const G=d&&U.find(b=>b.id===o&&xe(b,i)),$=L("section","rr-game");H=$,$.setAttribute("aria-label","Son Kart masası");const C=n.getRootNode(),Z=C.host?.dataset?.board==="renk-1",dn=C.activeElement,wn=n.contains(dn)?dn?.dataset?.rrFocus:null;async function _(b,Y={}){if(f||h.retryCommand||H!==$)return;const K={};f=K,w="",y();try{await r(b,Y),f===K&&(o=null)}catch{f===K&&(w="Hamle onaylanmadı. Sıranı ve bağlantını kontrol et.")}finally{f===K&&(f=null,H&&n.contains(H)&&y())}}function xn(b,Y){s||!d||H!==$||(Y||o===b.id?_("play",{cardId:b.id}):(o=b.id,y()))}const un=L("div","rr-board");let J=()=>{};const zn=ka($,un,xn,b=>J(b||G));q=()=>{zn.cancel(),H===$&&(H=null)};const Q=Rn("Kurallar","rr-tool rr-rules",()=>{M=!M,y()});if(Q.dataset.rrFocus="rules",Q.prepend(Xn("help")),Q.setAttribute("aria-expanded",String(M)),!Z){const b=L("div","rr-heading"),Y=Rn("","rr-tool rr-exit",p,!!f);Y.append(Xn("close")),Y.dataset.rrFocus="leave",Y.setAttribute("aria-label","Masadan ayrıl"),Y.title="Masadan ayrıl",b.append(ua(),L("h1","","Son Kart"),Q,Y),$.append(b)}M&&$.append(xa()),$.onkeydown=b=>{if(b.key!=="Escape")return;const Y=zn.cancel();!Y&&!M&&!o||(b.preventDefault(),b.stopPropagation(),!Y&&(M?M=!1:o=null,y()))};const hn=i.termination?"":ee(i,h.participants);if(hn||i.lastDeparture&&i.status==="running"){const b=L("p","rr-notice",hn||"Bir oyuncu ayrıldı. Kartları desteye döndü.");b.setAttribute("role","status"),$.append(b)}const sn=L("div","rr-status");sn.setAttribute("role","status");const W=L("div","rr-arena");if($.append(W),W.append(un),i.status!=="running"&&i.status!=="finished"){un.classList.add("rr-waiting");const b=L("div","rr-sample");for(const[nn,en]of[[4,8],[2,6],[1,4]])b.append(ke({color:nn,value:en}));const Y=(i.players?.length||0)>=2,K=i.status?Y?"Masa hazır":"Oyuncu bekleniyor":"Masaya bağlanıyorsun";if(sn.append(L("h2","",K),L("p","",Y?"İsterseniz şimdi başlayın. Dördüncü oyuncu gelince oyun otomatik başlar.":"En az 2 kişiyle başlayın. Dört kişi olunca kartlar dağıtılır.")),un.append(b,sn),i.status==="waiting"){const nn=L("div","rr-wait-seats");for(const[en,tn]of He(i.players,k?z:null).entries()){const fn=L("span",tn?"":"rr-empty",tn?k&&tn===z?"Sen":V(tn):"Boş yer");fn.dataset.side=String(en),fn.title=fn.textContent,nn.append(fn)}if(un.append(nn),h.role==="player"){const en=Rn(k?"Oyunu başlat":"Hazırım","rr-primary",()=>{_(k?"start":"ready")},s||k&&!Y);en.dataset.rrFocus="start",un.append(en)}}}else{const[b,Y]=fa(i,k?z:void 0,V,O,A,h.participants);(d||i.winner===z)&&sn.classList.add("rr-mine");const K=L("p","",Y);if(sn.append(L("h2","",b),K),i.lastCard){un.append(ga(i,k?z:null,V));const nn=L("div","rr-table"),en=Rn("","rr-deck",()=>{_("draw")},s||!O),tn=O?"Kart çek":"Deste";en.setAttribute("aria-label",tn+", "+i.stock+" kart"),en.dataset.rrFocus="draw";const fn=L("span","rr-stack");i.stock&&fn.append(Re()),en.append(fn,L("span","rr-caption",tn+" · "+i.stock));const qn=Rn("","rr-open",()=>{G&&xn(G,!0)},s||!G);qn.setAttribute("aria-label","Açık kart, "+ve(i.lastCard)+(G?". Seçili kartı oyna":"")),qn.append(ke(i.lastCard));const Tn=L("div","rr-direction");J=Ln=>{qn.classList.toggle("rr-match",!!Ln),K.textContent=Ln?ma(Ln,i,U.length===1):Y,ha(Tn,i,Ln,k?z:void 0,V,U.length===1)},J(G),nn.append(en,qn,Tn),un.append(nn)}un.append(sn)}if(h.retryCommand&&h.onRetry)$.append(Rn("Hamleyi tekrar dene","rr-primary rr-retry",h.onRetry,!!f));else if(w){const b=L("p","rr-notice",w);b.setAttribute("role","alert"),$.append(b)}if(U.length){const b=L("div","rr-controls");Z&&(Q.replaceChildren(Xn("help")),Q.title="Kurallar",Q.setAttribute("aria-label","Kurallar"),b.append(Q));const Y=L("div","rr-self");U.length===1&&i.status==="running"?Y.append(Ne()):Y.append(L("strong","","Elin"),L("span","",U.length+" kart")),b.append(Y),G?(b.append(Rn("Vazgeç","rr-tool rr-reset",()=>{o=null,y()},s)),b.append(Rn("Oyna","rr-primary",()=>xn(G,!0),s))):d&&i.phase==="duet"?b.append(Rn("Pas geç","rr-primary rr-pass",()=>{_("pass")},s)):d&&A&&b.append(L("span","rr-playable",A+" uygun kart"));const K=L("div","rr-hand");K.dataset.side="0",K.setAttribute("aria-label","Eldeki kartlar");for(const nn of U){const en=d&&xe(nn,i),tn=Rn("","rr-card",null,s||!en);tn.dataset.rrFocus="card-"+nn.id,tn.dataset.cardId=nn.id,tn.setAttribute("aria-pressed",String(G?.id===nn.id)),d&&!en&&tn.classList.add("rr-blocked"),tn.append(ke(nn));let fn=ve(nn);if(en&&U.length>1&&qe(nn,i))tn.append(L("span","rr-duet","Düet")),fn+=", düet hakkı";else if(en){const qn=Xn("check");qn.classList.add("rr-valid"),tn.append(qn)}else d&&(fn+=", eşleşmiyor");tn.title=fn,tn.setAttribute("aria-label",fn),!s&&en&&zn.bind(tn,nn),K.append(tn)}W.append(b,K)}else!k&&i.status==="running"&&$.append(L("p","rr-notice","İzleyici modundasın. Oyuncuların elleri gizli."));return Z&&!U.length&&$.append(Q),n.replaceChildren($),wn&&[...$.querySelectorAll("[data-rr-focus]")].find(Y=>Y.dataset.rrFocus===wn)?.focus({preventScroll:!0}),q}return{render:m,dispose:()=>q()}}const ya=`/* Container sizes refer to the space left below the room toolbar. */
:host {
  display: block;
  font-family: Inter, system-ui, sans-serif;
  color-scheme: dark;
}
.jg-surface[data-app-kind] {
  min-height: 100%;
  background: transparent;
}
.jg-surface[data-app-kind] > main#app {
  margin: auto;
  min-height: 0;
  padding: clamp(8px, 1.4cqw, 18px);
  display: block;
  position: static;
}
.jg-surface[data-app-kind] > main#app:has(.ok-waiting, .rr-waiting) {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: center;
  min-height: 100cqh;
}
button:focus-visible {
  outline: 2px solid #bdebcc;
  outline-offset: 2px;
}
button,
select {
  touch-action: manipulation;
}
.chess-board.can-move button {
  touch-action: none;
}

/* The table menu already supplies a name and confirmed exit. */
.okey-game .ok-heading {
  flex-wrap: nowrap;
}
.okey-game .ok-turn {
  order: 0;
  min-width: 0;
  max-width: none;
  margin-inline-start: auto;
}
.okey-game .ok-identity {
  flex: none;
  margin-inline-end: 8px;
}
.okey-game .ok-round {
  border: 0;
  padding: 0;
}
.okey-game .ok-identity h2,
.okey-game .ok-leave,
.tv-game .tv-tools,
.chess-tools .chess-button-quiet:last-child {
  display: none;
}

.tv-game {
  max-width: min(1100px, max(790px, calc((100cqh - 148px) * 1.4 + 254px)));
}
.tv-game .tv-panel {
  min-height: 0;
}
.chess-shell {
  --board-size: min(640px, max(266px, calc(100cqh - 160px)));
}
.chess-arena {
  min-width: 0;
}
@container (max-width: 728px) {
  .chess-shell {
    --board-size: min(100%, max(258px, calc(100cqh - 233px)));
  }
  .chess-layout {
    gap: 8px;
  }
  .chess-board-frame {
    margin: 3px 0 6px;
  }
  .chess-player {
    min-height: 36px;
    padding: 3px 0;
  }
  .chess-clock {
    font-size: 17px;
    min-width: 64px;
    padding: 4px 8px;
  }
  .chess-panel {
    gap: 8px;
  }
  .chess-status h2 {
    font-size: 16px;
  }
  .chess-status p {
    line-height: 1.3;
    font-size: 12px;
    margin-top: 1px;
  }
  .chess-status .chess-target-list {
    font-size: 13px;
  }
  .chess-moves {
    height: 43px;
    padding: 3px 8px;
  }
  .chess-moves:has(.chess-empty) {
    display: none;
  }
  .chess-tools {
    gap: 5px;
  }
  .chess-tools .chess-button {
    font-size: 12px;
    padding: 7px 4px;
    flex: 1;
  }
}
@container (max-height: 560px) and (min-width: 508px) {
  .tv-game {
    max-width: min(100%, max(420px, calc((100cqh - 80px) * 1.36 + 174px)));
  }
  .tv-game .tv-layout {
    grid-template-columns: minmax(0, 1fr) 160px;
    gap: 14px;
  }
  .tv-game .tv-player {
    min-height: 32px;
  }
  .tv-game .tv-panel {
    display: flex;
    gap: 9px;
    align-items: stretch;
    padding: 5px 0;
    border: 0;
  }
  .tv-game .tv-panel .tv-hint {
    font-size: 11px;
  }
  .tv-game .tv-dice .tv-die {
    width: 30px;
  }
  .chess-shell {
    --board-size: min(100%, max(200px, calc(100cqh - 76px)));
  }
  .chess-layout {
    grid-template-columns: minmax(0, var(--board-size)) minmax(164px, 220px);
    gap: 15px;
  }
  .chess-player {
    min-height: 26px;
    padding: 1px 0;
  }
  .chess-clock {
    font-size: 15px;
    padding: 2px 5px;
  }
  .chess-board-frame {
    margin: 3px 0;
    padding: 2px;
  }
  .chess-panel {
    gap: 6px;
    padding-top: 4px;
  }
  .chess-status h2 {
    font-size: 15px;
  }
  .chess-moves {
    order: 2;
    height: clamp(42px, 100cqh - 218px, 140px);
  }
  .chess-tools {
    display: grid;
    gap: 4px;
  }
  .chess-tools .chess-button {
    padding: 6px;
    font-size: 12px;
  }
}
@container (max-height: 464px) {
  .jg-surface[data-app-kind] > main#app {
    padding: 5px 8px;
  }
}
/* Horizontal racks are already handled by the shared Okey sheet. Only
   compress the phone layout when the extra room toolbar reduces its height. */
@container (max-height: 685px) and (max-width: 555px) {
  .jg-surface[data-app-kind='okey101'] > main#app {
    padding-block: 4px;
  }
  .okey-game[data-variant='okey101'] .ok-heading {
    margin-bottom: 4px;
  }
  .okey-game[data-variant='okey101'] .ok-table:not(.is-waiting) {
    --rail-width: 72px;
    padding-block: 11px 14px;
  }
  .okey-game[data-variant='okey101'] .ok-players .ok-player[data-side] {
    padding-block: 1px;
  }
  .okey-game[data-variant='okey101'] .ok-table:is([data-seats='3'], [data-seats='4']) .ok-center {
    gap: 9px 2px;
    margin-block: 5px;
  }
  .okey-game[data-variant='okey101'] .ok-center :is(.ok-tile, .ok-tile-back, .ok-discard-outline) {
    --size: 32px;
  }
  .okey-game[data-variant='okey101'] .ok-center small {
    margin-top: 7px;
  }
  .okey-game[data-variant='okey101'] .ok-rack-section {
    margin-top: 8px;
  }
  .okey-game[data-variant='okey101'] .ok-rack-tools {
    gap: 4px 6px;
    margin-bottom: 5px;
  }
  .okey-game[data-variant='okey101'] .ok-auto-tools .ok-action {
    min-height: 33px;
    padding-block: 5px;
  }
  .okey-game[data-variant='okey101'] .ok-rack {
    padding-block: 9px 4px;
    row-gap: 6px;
    border-bottom-width: 4px;
  }
  .okey-game[data-variant='okey101'] .ok-rack .ok-tile {
    max-height: clamp(37px, (100cqh - 363px) / 3, 60px);
  }
}
/* The inner game can still hit its phone breakpoint after the room gutters
   are subtracted. Keep the central tiles in one row with the landscape rack. */
@container (max-height: 570px) and (min-width: 556px) and (max-width: 590px) {
  .okey-game[data-variant] .ok-table:not(.is-waiting) {
    grid-template-areas:
      'left far right'
      'left play right'
      'left near right';
  }
  .okey-game[data-variant] .ok-table:is([data-seats='3'], [data-seats='4']) .ok-center {
    display: flex;
    gap: min(2.8cqi, 16px);
  }
}
@container (max-height: 320px) and (min-width: 556px) {
  .okey-game[data-variant] .ok-rack .ok-tile {
    max-height: clamp(38px, (100cqh - 221px) / 2, 54px);
  }
}
@container (max-height: 304px) and (min-width: 556px) {
  .jg-surface[data-app-kind='okey'] > main#app,
  .jg-surface[data-app-kind='okey101'] > main#app {
    padding-block: 2px;
  }
  .okey-game[data-variant] .ok-heading {
    margin-bottom: 2px;
  }
  .okey-game[data-variant] .ok-table:not(.is-waiting) {
    --rail-width: 59px;
    --rail-depth: 21px;
    padding-block: 9px 12px;
  }
  .okey-game[data-variant] .ok-table .ok-player-score {
    white-space: nowrap;
  }
  .okey-game[data-variant] .ok-table .ok-center {
    margin-block: 4px 0;
  }
  .okey-game[data-variant] .ok-rack-section {
    margin-top: 4px;
  }
  .okey-game[data-variant] .ok-auto-tools .ok-action {
    min-height: 30px;
    padding-block: 3px;
  }
}
@container (max-width: 355px) {
  .okey-game .ok-rack {
    grid-template-columns: repeat(8, minmax(0, 1fr));
    gap: 9px 3px;
  }
  .okey-game .ok-rack .ok-tile {
    --size: calc(12.5cqi - 3px);
  }
  .okey-game .ok-heading {
    margin-bottom: 5px;
  }
}
@container (max-height: 410px) {
  .okey-game .ok-table.is-waiting {
    padding-block: 20px;
  }
  .okey-game .ok-table.is-waiting .ok-player {
    min-width: 0;
    max-width: 31%;
  }
  .okey-game .ok-waiting {
    padding-block: 10px 0;
  }
  .rr-board.rr-waiting {
    min-height: 0;
    padding-block: 18px;
    gap: 12px;
  }
  .ok-waiting .ok-table-mark,
  .rr-waiting .rr-sample {
    display: none;
  }
}
`,va=`/* Generated by npm run sync:builtin-games from apps-examples/src/style.css */
:root {
  font: 15px system-ui;
  color: #e8edf7;
  background: #101624;
  color-scheme: dark;
}
* {
  box-sizing: border-box;
}
body {
  margin: 0;
}
header {
  padding: 18px 24px;
  display: flex;
  justify-content: space-between;
  border-bottom: 1px solid #30394c;
}
main {
  padding: 24px;
  max-width: 1100px;
  margin: auto;
}
button,
input,
select {
  font: inherit;
  padding: 9px 13px;
  border-radius: 8px;
  border: 1px solid #4a5874;
  background: #202b40;
  color: inherit;
}
button {
  cursor: pointer;
}
button:hover {
  background: #334769;
}
button:disabled {
  opacity: 0.45;
  cursor: default;
}
input {
  max-width: 100%;
}
form,
.toolbar {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  margin: 14px 0;
}
.card {
  padding: 16px;
  border: 1px solid #39445c;
  border-radius: 12px;
  margin: 12px 0;
}
.muted {
  color: #a5b3cc;
}
body[data-app-kind='chess'] {
  background: #14171c;
  color: #e6e8eb;
  font-family: Inter, system-ui, sans-serif;
}
body[data-app-kind='chess'] header {
  display: none;
}
body[data-app-kind='chess'] #error:empty {
  display: none;
}
body[data-app-kind='chess'] main {
  max-width: 1080px;
  padding: clamp(10px, 2.2vw, 24px);
  container-type: inline-size;
}
.chess-shell {
  --board-size: min(660px, max(320px, calc(100dvh - 162px)));
}
.chess-layout {
  display: grid;
  grid-template-columns: minmax(0, var(--board-size)) minmax(220px, 260px);
  gap: 28px;
  justify-content: center;
  align-items: start;
}
.chess-player {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 6px 0;
  min-height: 48px;
}
.chess-player-dot {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  flex-shrink: 0;
}
.chess-player-dot.light {
  background: #f1efe6;
}
.chess-player-dot.dark {
  background: #22262c;
  box-shadow: inset 0 0 0 1.5px #6b727d;
}
.chess-player-info {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  flex: 1;
}
.chess-player-name {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.chess-player-name strong {
  font-size: 14px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
  overflow: hidden;
}
.chess-tag {
  font-size: 11px;
  font-weight: 700;
  color: #14171c;
  background: #7cc47f;
  border-radius: 4px;
  padding: 2px 6px;
}
.chess-captured {
  display: flex;
  flex-wrap: wrap;
}
.chess-captured .chess-piece {
  width: 16px;
  height: 18px;
  filter: none;
  margin-right: -3px;
}
.chess-clock {
  font-size: 22px;
  line-height: 1;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  padding: 8px 12px;
  border-radius: 6px;
  min-width: 84px;
  text-align: center;
  flex-shrink: 0;
  color: #7c838e;
  background: #1c2026;
}
.chess-player.is-active .chess-clock {
  color: #14171c;
  background: #e6e8eb;
}
.chess-clock.is-low,
.chess-player.is-active .chess-clock.is-low {
  color: #fff;
  background: #c4473b;
}
.chess-board-frame {
  position: relative;
  margin: 10px 0;
  padding: 5px;
  background: linear-gradient(135deg, #956b4a, #533523 42%, #754e32 75%, #a87d54);
  border-radius: 10px;
  box-shadow: 0 0 0 1px #caa47277, 0 4px 0 #3a271c, 0 13px 28px #0004;
}
.chess-board {
  display: grid;
  grid-template-columns: repeat(8, minmax(0, 1fr));
  grid-template-rows: repeat(8, minmax(0, 1fr));
  aspect-ratio: 1;
  width: 100%;
  overflow: hidden;
  border-radius: 4px;
  user-select: none;
  -webkit-user-select: none;
  -webkit-tap-highlight-color: transparent;
  container-type: inline-size;
}
.chess-board.can-move {
  touch-action: none;
}
button.chess-square {
  position: relative;
  display: grid;
  place-items: center;
  border: 0;
  border-radius: 0;
  padding: 0;
  min-width: 0;
  min-height: 0;
  aspect-ratio: 1;
  isolation: isolate;
  cursor: pointer;
}
.chess-square.is-draggable {
  cursor: grab;
}
.chess-square.light,
.chess-square.light:hover {
  background: #ede0c4;
}
.chess-square.dark,
.chess-square.dark:hover {
  background: #508175;
}
.chess-square.is-last-move.light {
  background: #ece6a3;
}
.chess-square.is-last-move.dark {
  background: #a2ba72;
}
.chess-square.is-selected.light,
.chess-square.is-selected.dark {
  background: #ffcc68;
  box-shadow: inset 0 0 0 3px #8c5119aa;
}
.chess-square.is-check {
  background: radial-gradient(circle, #ff3b2f 0%, #e0352b 35%, #c2302700 75%), #b6584f !important;
}
.chess-square.is-drop-hover {
  box-shadow: inset 0 0 0 4px #fff8dd;
  background: #6ecbad;
}
.chess-square.is-drag-source .chess-piece {
  opacity: 0.3;
}
.chess-square:focus-visible {
  outline: 3px solid #e0a641;
  outline-offset: -3px;
  z-index: 2;
}
.chess-square.is-legal::after {
  content: '';
  position: absolute;
  inset: 34%;
  border-radius: 50%;
  background: #103e3b;
  box-shadow: 0 0 0 clamp(1.5px, .38cqw, 3px) #e7fff3, 0 2px 5px #182b2777;
  pointer-events: none;
  z-index: 1;
}
.chess-square.is-capture::after {
  inset: 6%;
  border: clamp(3px, .8cqw, 6px) solid #b43b27;
  box-shadow: 0 0 0 2px #ffebbd, inset 0 0 0 1px #ffebbd;
  background: transparent;
}
.chess-piece {
  width: 94%;
  height: 94%;
  stroke-width: 1.6;
  stroke-linejoin: round;
  stroke-linecap: round;
  filter: drop-shadow(0 2px 1px #0004);
  pointer-events: none;
}
.chess-drag-ghost {
  position: fixed;
  left: 0;
  top: 0;
  z-index: 50;
  pointer-events: none;
  filter: drop-shadow(0 8px 6px #0005);
  scale: 1;
  transform: none;
  margin: 0;
  max-width: none;
}
.piece-white {
  fill: #fff9e9;
  stroke: #3c3026;
}
.piece-black {
  fill: #17232c;
  stroke: #f2e5cc;
}
.piece-black .piece-cross {
  stroke: #2a2f2b;
}
.piece-white .piece-eye {
  fill: #2f3530;
  stroke: none;
}
.piece-black .piece-eye {
  fill: #e2e2d2;
  stroke: none;
}
.chess-file,
.chess-rank {
  position: absolute;
  font-size: clamp(9px, 1.2vw, 12px);
  line-height: 1;
  font-weight: 700;
  pointer-events: none;
}
.chess-file {
  bottom: 4px;
  right: 5px;
}
.chess-rank {
  top: 4px;
  left: 5px;
}
.chess-square.light .chess-file,
.chess-square.light .chess-rank {
  color: #355b52;
}
.chess-square.dark .chess-file,
.chess-square.dark .chess-rank {
  color: #fff7da;
}
.chess-overlay {
  position: absolute;
  inset: 0;
  z-index: 10;
  display: grid;
  place-items: center;
  background: #0e1014b8;
  border-radius: 4px;
  padding: 16px;
}
.chess-overlay-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
  text-align: center;
  background: #1c2026;
  border-radius: 10px;
  padding: 24px 28px;
  box-shadow: 0 20px 50px #0008;
  max-width: 100%;
}
.chess-overlay-card p {
  margin: 0;
  color: #a3aab4;
  font-size: 14px;
}
.chess-promotion-choices {
  display: flex;
  gap: 8px;
}
button.chess-promotion-choice {
  width: 64px;
  height: 64px;
  padding: 6px;
  border: 0;
  border-radius: 8px;
  background: #ebecd0;
}
button.chess-promotion-choice:hover {
  background: #f6eb72;
}
.chess-promotion-choice .chess-piece {
  width: 100%;
  height: 100%;
}
.chess-result .chess-overlay-card {
  min-width: min(300px, 100%);
  padding: 30px 32px 24px;
  border-top: 6px solid #8a919c;
  animation: chess-pop 0.35s cubic-bezier(0.2, 1.4, 0.4, 1);
}
.chess-result h2 {
  margin: 0;
  font-size: 44px;
  line-height: 1;
  font-weight: 800;
  letter-spacing: -1.5px;
}
.chess-result.is-win .chess-overlay-card {
  border-color: #6fcf73;
}
.chess-result.is-win h2 {
  color: #7fdc83;
}
.chess-result.is-win {
  background: radial-gradient(circle, #3e8c4140 0%, #0e1014c8 70%);
}
.chess-result.is-lose .chess-overlay-card {
  border-color: #e0574b;
}
.chess-result.is-lose h2 {
  color: #f0766b;
}
.chess-result.is-lose {
  background: radial-gradient(circle, #a8352b40 0%, #0e1014d0 70%);
}
.chess-result-actions {
  display: flex;
  gap: 8px;
  margin-top: 6px;
}
@keyframes chess-pop {
  from {
    transform: scale(0.85);
    opacity: 0;
  }
}
.chess-panel {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding-top: 54px;
}
.chess-status h2 {
  font-size: 20px;
  font-weight: 700;
  margin: 0;
}
.chess-status p {
  color: #8a919c;
  font-size: 13px;
  margin: 4px 0 0;
}
.chess-status .chess-target-list {
  color: var(--app-text, #fff);
  font-weight: 650;
  font-size: 15px;
  font-variant-numeric: tabular-nums;
}
.chess-offer {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
  margin-top: 12px;
}
.chess-offer strong {
  grid-column: 1 / -1;
  font-size: 13px;
}
.chess-status.in-check h2,
.chess-status.is-lose h2 {
  color: #f0766b;
}
.chess-status.is-win h2 {
  color: #7fdc83;
}
.chess-moves {
  list-style: none;
  margin: 0;
  padding: 4px 0;
  height: clamp(100px, 29dvh, 260px);
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-color: #3a404a transparent;
  background: #1a1d22;
  border-radius: 6px;
}
.chess-empty {
  color: #6d747f;
  font-size: 13px;
  padding: 12px 14px;
}
.chess-move-row {
  display: grid;
  grid-template-columns: 34px 1fr 1fr;
  padding: 2px 8px;
  font-variant-numeric: tabular-nums;
  font-size: 13px;
}
.chess-move-row span {
  padding: 4px 6px;
  border-radius: 4px;
}
.chess-move-number {
  color: #6d747f;
}
.chess-move-row .is-latest {
  background: #2c323b;
  font-weight: 600;
}
.chess-tools {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.chess-button {
  border: 0;
  background: #262b33;
  color: #dfe2e6;
  border-radius: 6px;
  padding: 10px 14px;
  font-size: 13px;
  font-weight: 500;
  text-align: center;
}
.chess-button:hover {
  background: #313741;
}
.chess-button-primary {
  background: #6fbf73;
  color: #10140f;
  font-weight: 700;
}
.chess-button-primary:hover {
  background: #82cf86;
}
.chess-button-quiet {
  background: transparent;
  color: #8a919c;
}
.chess-button-danger {
  color: #f0948a;
}
@container (max-width: 728px) {
  .chess-arena { width: min(100%, var(--board-size)); margin: auto; }
  .chess-layout { grid-template-columns: minmax(0, 1fr); gap: 12px; }
  .chess-panel { padding-top: 0; }
  .chess-tools { flex-direction: row; flex-wrap: wrap; }
  .chess-moves { order: 2; height: 105px; }
  .chess-result .chess-overlay-card { padding: 16px; }
  .chess-promotion .chess-overlay-card { padding: 12px; }
  button.chess-promotion-choice { width: clamp(36px, 16cqw, 62px); height: auto; aspect-ratio: 1; }
}
@media (max-width: 760px) {
  body[data-app-kind='chess'] main {
    padding: 12px 10px;
  }
  .chess-layout {
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
  }
  .chess-panel {
    padding-top: 0;
  }
  .chess-moves {
    height: 140px;
  }
  .chess-tools {
    flex-direction: row;
    flex-wrap: wrap;
  }
  .chess-tools .chess-button {
    flex: 1;
  }
  .chess-result h2 {
    font-size: 34px;
  }
}
@media (prefers-reduced-motion: reduce) {
  .chess-result .chess-overlay-card {
    animation: none;
  }
}
.rack {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  padding: 14px;
  background: #27394a;
  border-radius: 10px;
}
.tile {
  min-width: 44px;
  background: #edf1e4;
  color: #102338;
  border: 2px solid #cad4c0;
  font-weight: 700;
  font-size: 20px;
}
.tile.selected {
  border-color: #ffbc21;
  transform: translateY(-5px);
}
.tile.red {
  color: #b52631;
}
.tile.yellow {
  color: #93620b;
}
.tile.blue {
  color: #174daa;
}
.tile.black {
  color: #111;
}
canvas {
  width: 100%;
  aspect-ratio: 1.5;
  background: #203d35;
  border-radius: 12px;
}
#error {
  margin: 10px 24px;
  color: #ffacac;
  min-height: 20px;
}
.row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  margin: 8px 0;
}
.row label {
  flex: 1;
}
.group {
  display: flex;
  gap: 6px;
  align-items: center;
  margin: 8px 0;
}
h2 {
  font-size: 22px;
}
h3 {
  font-size: 17px;
}
`,wa=`/* Generated by npm run sync:builtin-games from apps-examples/src/theme.css */
:root {
  --app-bg: #0a0a0c; --app-surface: #17171b; --app-elevated: #25252b;
  --app-text: #ececf0; --app-muted: #9898a4; --app-border: #34343c;
  --app-accent: #c5d1aa; --app-accent-text: #172015;
  color-scheme: dark; background: var(--app-bg); color: var(--app-text);
}
:root[data-app-theme='light'] {
  --app-bg: #f1f5f9; --app-surface: #fafbfd; --app-elevated: #e2e8f0;
  --app-text: #0f172b; --app-muted: #62748e; --app-border: #d1d9e5;
  --app-accent: #b2d87b; --app-accent-text: #172015; color-scheme: light;
}
body, body.app-lobby-open, body[data-app-kind='chess'], body[data-app-kind='okey'], body[data-app-kind='okey101'] {
  background: var(--app-bg); color: var(--app-text);
}
header, .card { border-color: var(--app-border); }
.app-lobby .lobby-list, .app-lobby .lobby-menu-options, .app-lobby .lobby-modal .lobby-create,
.chess-overlay-card, .chess-moves { background: var(--app-surface); color: var(--app-text); border-color: var(--app-border); }
.app-lobby .lobby-room, .app-lobby .lobby-columns { border-color: var(--app-border); }
.app-lobby .lobby-room h2 { color: var(--app-text); }
.app-lobby .lobby-own { color: var(--app-text); }
.app-lobby .lobby-room:hover, .chess-move-row .is-latest { background: var(--app-elevated); }
.app-lobby .lobby-button, .app-lobby input, .app-lobby select, .chess-button,
body:not([data-app-kind='chess']) :is(input, select) {
  background: var(--app-surface); color: var(--app-text); border-color: var(--app-border);
}
.app-lobby .lobby-button:hover, .chess-button:hover { background: var(--app-elevated); }
.app-lobby .lobby-primary, .app-lobby .lobby-play, .chess-button-primary {
  background: var(--app-accent); color: var(--app-accent-text); border-color: var(--app-accent);
}
.app-lobby .lobby-primary:hover, .app-lobby .lobby-play:hover, .chess-button-primary:hover { background: var(--app-accent); filter: brightness(1.06); }
.app-lobby .lobby-heading p, .app-lobby .lobby-columns, .app-lobby .lobby-footer,
.app-lobby .lobby-empty p, .app-lobby .lobby-status, .app-lobby .lobby-seats,
.app-lobby .lobby-create label, .app-lobby .lobby-room-menu summary,
.chess-status p, .chess-empty, .chess-move-number, .chess-overlay-card p, .chess-button-quiet, .muted {
  color: var(--app-muted);
}
.app-lobby .lobby-tab[aria-pressed='true'] { background: var(--app-elevated); color: var(--app-text); }
.app-lobby .lobby-quiet { background: transparent; color: var(--app-muted); }
.app-lobby .lobby-danger, .chess-button-danger { color: light-dark(#a22d26, #f0948a); }
.app-lobby .lobby-form-error { color: light-dark(#a22d26, #efaaa0); }
.app-lobby input::placeholder { color: var(--app-muted); }
.app-lobby :is(button,input,select,summary):focus-visible { outline-color: var(--app-accent); }
.app-lobby .lobby-skeleton::before { background: var(--app-elevated); }
.app-lobby .lobby-seat-dots i { border-color: var(--app-muted); }
.app-lobby .lobby-seat-dots i.occupied { background: var(--app-accent); border-color: var(--app-accent); }
`,Pe=`/* Generated by npm run sync:builtin-games from apps-examples/src/okey.css */

body:is([data-app-kind='okey'], [data-app-kind='okey101']) {
  min-height: 100svh;
  background: #101a18;
  color: #ecefe7;
  font-family: Inter, system-ui, sans-serif;
}
body:is([data-app-kind='okey'], [data-app-kind='okey101']) > header,
body:is([data-app-kind='okey'], [data-app-kind='okey101']) #error:empty { display: none; }
body:is([data-app-kind='okey'], [data-app-kind='okey101']):not(.app-lobby-open) main {
  display: flex;
  align-items: flex-start;
  justify-content: center;
  min-height: 100svh;
  max-width: 1152px;
  padding: clamp(10px, 2.2vw, 24px);
  padding-block-start: clamp(12px, calc((100svh - 680px) / 2), 62px);
}
body:is([data-app-kind='okey'], [data-app-kind='okey101']):not(.app-lobby-open) main:has(.is-waiting) {
  align-items: center;
}
.okey-game {
  --ink: var(--app-text, #f2f3ea);
  --muted: var(--app-muted, #acbcb4);
  --line: var(--app-border, #34453d);
  --paper: var(--app-surface, #1d2b26);
  --hint: var(--app-accent, #bbe59e);
  --action-ink: var(--app-accent-text, #162615);
  container: okey / inline-size;
  width: 100%;
  min-width: 0;
  max-width: 880px;
  margin-inline: auto;
  font: 500 14px/1.35 Inter, system-ui, sans-serif;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}
.okey-game[data-variant='okey'] { max-width: 710px; }
.okey-game *, .okey-game *::before, .okey-game *::after, .ok-drag-ghost { box-sizing: border-box; }
.okey-game :is(p, h2, h3) { margin: 0; }
.okey-game button {
  cursor: pointer;
  color: inherit;
  border: 0;
  padding: 0;
  background: transparent;
  font: inherit;
  -webkit-tap-highlight-color: transparent;
  touch-action: manipulation;
}
.okey-game button:disabled { cursor: default; opacity: 1; }
.okey-game :is(button, select):focus-visible { outline: 2px solid #91c967; outline-offset: 3px; }
.okey-game .ok-action {
  min-height: 36px;
  padding: 8px 12px;
  border-radius: 9px;
  border: 1px solid var(--line);
  background: var(--paper);
  color: var(--ink);
  font-size: 12px;
  font-weight: 600;
  transition: background .15s, border-color .15s;
}
.okey-game .ok-action:hover:not(:disabled) { border-color: var(--hint); filter: brightness(1.12); }
.okey-game .ok-action:disabled { opacity: .46; }
.okey-game .ok-primary {
  color: var(--action-ink);
  background: var(--hint);
  border-color: transparent;
  font-weight: 700;
  padding: 12px 22px;
  font-size: 14px;
}
.okey-game .ok-quiet { background: transparent; color: var(--muted); }
.ok-heading, .ok-identity, .ok-turn, .ok-player, .ok-center, .ok-rack-tools, .ok-sort-tools,
.ok-auto-tools, .ok-selection-tools, .ok-joker-picker, .ok-meld, .ok-meld-rows, .ok-draft-tray {
  display: flex;
  align-items: center;
}
.ok-heading { min-width: 0; margin-block-end: 14px; gap: 8px; }
.ok-identity { gap: 12px; }
.ok-identity h2 { font-size: clamp(18px, 3.2cqi, 24px); font-weight: 700; letter-spacing: -.04em; }
.ok-round { font-size: 12px; color: var(--muted); border-inline-start: 1px solid var(--line); padding-inline-start: 12px; }
.ok-turn {
  margin-inline-start: auto;
  max-width: 45%;
  gap: 8px;
  font-size: 13px;
  color: var(--muted);
  padding-right: 8px;
}
.ok-turn span:last-child, .ok-player strong, .ok-player-score { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.ok-status-dot { flex: 0 0 7px; height: 7px; border-radius: 50%; background: currentColor; }
.ok-turn.is-yours { color: var(--ink); font-weight: 650; }
.ok-turn.is-yours .ok-status-dot { color: #9cde79; box-shadow: 0 0 0 4px #91c96724; }
.okey-game .ok-icon { width: 36px; padding: 0; font-size: 16px; line-height: 1; }
.okey-game .ok-leave { font-size: 22px; font-weight: 400; }
.ok-instructions, .okey-game .ok-presence-notice {
  margin-block-end: 14px;
  padding: 13px 16px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--paper);
  color: var(--ink);
  font-size: 13px;
  line-height: 1.55;
}
.ok-instructions p + p { margin-block-start: 7px; }
.okey-game .ok-presence-notice { color: #f7deb0; background: #302920; border-color: #725731; }

.ok-table {
  --wing: 0px;
  --rail-width: clamp(102px, 16cqi, 138px);
  --rail-depth: clamp(30px, 5cqi, 41px);
  display: grid;
  align-items: center;
  grid-template-columns: var(--wing) minmax(0, 1fr) var(--wing);
  grid-template-areas: "left far right" "left play right" "left near right";
  direction: ltr;
  position: relative;
  isolation: isolate;
  padding: clamp(16px, 2.9cqi, 28px);
  border-radius: 16px;
  background:
    linear-gradient(162deg, #b98b57, #815839 34%, #5a351f 67%, #8e6040) border-box;
  color: #f2f6ee;
  box-shadow: inset 0 1px 0 #f0c79e99, inset 0 -4px 0 #392417, 0 10px 22px #0002;
}
.ok-table::before, .ok-table::after {
  content: '';
  position: absolute;
  z-index: -1;
  pointer-events: none;
}
.ok-table::before {
  inset: 8px 8px 11px;
  border-radius: 10px;
  border: 1px solid #352619;
  background:
    url("data:image/svg+xml,%3Csvg viewBox='0 0 140 140' xmlns='http://www.w3.org/2000/svg'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.7' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Cpath fill='%23fff' filter='url(%23n)' opacity='.11' d='M0 0h140v140H0z'/%3E%3C/svg%3E") repeat 0 0 / 126px,
    radial-gradient(ellipse 75% 105% at 50% 48%, #286455, #16443a 69%, #10392e);
  box-shadow: 0 -1px 0 #0003, 0 1px 0 #e8b2737a, inset 0 4px 12px #08211cb3;
}
.ok-table::after { inset: 16px 16px 19px; border: 1px solid #f5d59840; border-radius: 6px; }
.ok-table:is([data-seats="3"], [data-seats="4"]) { --wing: clamp(82px, 15cqi, 132px); }
.ok-players { display: contents; }
.ok-table > :is(.ok-center, .ok-waiting, .ok-result) { grid-area: play; min-width: 0; }
.ok-player { gap: 9px; min-width: 0; max-width: 185px; }
.okey-game .ok-players .ok-player[data-side] {
  grid-area: far;
  min-width: 0;
  max-width: 100%;
  justify-self: center;
  justify-content: center;
  gap: 7px;
  padding: 4px;
}
.okey-game .ok-players .ok-player[data-side="near"] { grid-area: near; }
.okey-game .ok-table.is-waiting .ok-players .ok-player[data-side] { max-width: 100%; }
.okey-game .ok-players .ok-player:is([data-side="right"],[data-side="left"]) {
  display: grid;
  grid-area: right;
  grid-template-areas: "name name" "last hand";
  justify-items: center;
  align-content: center;
  text-align: center;
}
.okey-game .ok-players .ok-player[data-side="left"] {
  grid-area: left;
  grid-template-areas: "name name" "hand last";
}
.okey-game .ok-players .ok-player .ok-player-details {
  display: block;
  grid-area: name;
  max-width: 100%;
}
.ok-players .ok-player.is-active strong { color: #d4ffac; }
.ok-players .ok-player:is([data-side="left"],[data-side="right"]) .ok-initial { display: none; }
.ok-players .ok-discard-pile { grid-area: last; }
.ok-closed-rack {
  grid-area: hand;
  width: var(--rail-width);
  height: var(--rail-depth);
  flex: none;
  display: grid;
  place-content: center;
  pointer-events: none;
}
.ok-rail {
  display: grid;
  grid-template-columns: repeat(var(--slots), minmax(0, 1fr));
  grid-template-rows: repeat(2, minmax(0, 1fr));
  width: var(--rail-width);
  height: var(--rail-depth);
  padding: 3px 4px;
  gap: 2px 1px;
  border-radius: 4px;
  background: linear-gradient(#b88251, #734523 46%, #b17d4c 50%, #633b20 56%, #96643f);
  box-shadow: inset 0 1px #f9d19e88, 0 2px #492714, 1px 3px 5px #0006;
}
.ok-rail i {
  display: grid;
  place-items: center;
  border-radius: 2px;
  background: linear-gradient(130deg, #fffce9, #e0c79e);
  box-shadow: inset 0 -1px #bfa479;
}
.ok-rail i::after {
  content: '';
  width: 35%;
  aspect-ratio: 1;
  transform: rotate(45deg);
  border: 1px solid #c5a779;
}
.ok-player.is-active .ok-rail { outline: 2px solid #bbef89; outline-offset: 2px; }
.ok-player:is([data-side="left"],[data-side="right"]) .ok-closed-rack {
  width: var(--rail-depth);
  height: var(--rail-width);
}
.ok-player:not(:has(.ok-discard-pile)) .ok-closed-rack { grid-column: 1 / -1; }
.ok-player[data-side="right"] .ok-rail { transform: rotate(-90deg); }
.ok-player[data-side="left"] .ok-rail { transform: rotate(90deg); }
.ok-player[data-side="far"] .ok-rail { transform: rotate(180deg); }
.ok-player-details { min-width: 0; }
.ok-player strong { display: block; font-size: 13px; font-weight: 650; }
.ok-player-score { display: block; color: var(--muted); font-size: 11px; margin-top: 2px; }
.ok-table .ok-player-score { color: #c0d8cd; }
.ok-initial {
  display: grid;
  place-items: center;
  flex-shrink: 0;
  width: 34px;
  aspect-ratio: 1;
  border-radius: 50%;
  background: #ddc197;
  color: #443425;
  font-weight: 700;
}
.ok-player[data-side="far"] .ok-initial { background: #b1d7e7; color: #173b47; }
.ok-player.is-active .ok-initial {
  box-shadow: 0 0 0 2px #163e31, 0 0 0 4px #b9ee91;
}
.ok-discard-pile { margin-inline-start: 4px; }
.ok-table.is-waiting { padding-block: clamp(25px, 5cqi, 48px); }
.ok-waiting, .ok-result {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 9px;
  text-align: center;
  padding-block: clamp(22px, 4cqi, 44px) 14px;
}
.ok-result span { color: #d3e8de; }
.ok-waiting strong, .ok-result strong { font-size: 19px; }
.ok-waiting p { color: #d3e8de; font-size: 13px; max-width: 340px; }
.ok-waiting .ok-primary, .ok-result .ok-primary { background: #d1efab; color: #1d3621; border: 1px solid #dff7c9; }
.ok-table-mark { display: flex; gap: 3px; margin-block: 0 18px; }
.ok-table-mark .ok-tile:first-child { transform: translateY(7px) rotate(-12deg); }
.ok-table-mark .ok-tile:last-child { transform: translateY(7px) rotate(12deg); }
.ok-center {
  gap: clamp(10px, 2.8cqi, 28px);
  justify-content: center;
  margin-block: clamp(12px, 2.4cqi, 24px) clamp(6px, 1.3cqi, 12px);
}
.ok-center small { display: block; margin-top: 13px; font-size: 12px; text-align: center; color: #d4e7dd; }
.ok-divider { align-self: stretch; width: 1px; background: linear-gradient(transparent, #e5d8a244, transparent); }
.ok-indicator, .ok-center :is(.ok-stock, .ok-previous-tile, .ok-discard-zone) {
  display: flex;
  min-width: 0;
  flex-direction: column;
  align-items: center;
}
.okey-game .ok-center .ok-action {
  color: #f4f7ec;
  opacity: 1;
  background: transparent;
  border: none;
  padding: 0;
  font-size: inherit;
  font-weight: 500;
}
.okey-game .ok-tile, .ok-drag-ghost, .ok-tile-back, .ok-discard-outline {
  --size: clamp(42px, 7.7cqi, 62px);
  width: var(--size);
  aspect-ratio: .745;
  flex: none;
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  border-radius: 7px;
  user-select: none;
  font-family: Inter, system-ui, sans-serif;
  line-height: 1;
}
.okey-game .ok-tile, .ok-drag-ghost {
  min-width: 0;
  padding: 0;
  border: 1px solid #e8dec2;
  border-bottom: 4px solid #c6bb9e;
  background: linear-gradient(135deg, #fffdf3 0%, #fff8e6 46%, #efe4ce 100%);
  color: #212934;
  box-shadow: inset 1px 1px 2px #fff, inset -2px -2px 3px #b9ae8b40, 1px 3px 4px #0005;
}
.okey-game .ok-tile.red, .ok-drag-ghost.red { color: #bd332b; }
.okey-game .ok-tile.yellow, .ok-drag-ghost.yellow { color: #a26409; }
.okey-game .ok-tile.blue, .ok-drag-ghost.blue { color: #185ca5; }
.ok-tile-number { font-size: calc(var(--size) * .63); font-weight: 775; letter-spacing: -.065em; padding-right: .06em; }
.ok-tile-seal { font-size: calc(var(--size) * .19); margin-top: 6%; opacity: .8; font-weight: 700; }
:is(.is-wild,.is-fake) > .ok-tile-seal { font-size: max(8px, calc(var(--size) * .2)); margin-top: 4%; }
.okey-game .ok-tile.is-wild, .ok-drag-ghost.is-wild {
  background: linear-gradient(140deg, #fff8d9, #ffe399 75%, #f4c66a);
  border-color: #fceabd;
  border-bottom-color: #bd903c;
}
.okey-game .ok-tile.is-fake { background: repeating-linear-gradient(-45deg, #dce8e2, #dce8e2 3px, #edf5f1 4px, #edf5f1 6px); }
.ok-tile-back {
  font-size: 21px;
  font-weight: 750;
  color: #174038;
  border: 3px solid #eee5cd;
  background: repeating-linear-gradient(45deg, #d4caac, #d4caac 2px, #dcd2b6 2px, #dcd2b6 4px);
  box-shadow: 1px 2px 0 #9b8f73, 2px 4px 0 #ede4ce, 3px 6px 0 #988970, 4px 7px 7px #0004;
}
.ok-tile-back.is-empty { background: #223e34; color: #d5d7cc; border: 1px dashed #b3c0a5; box-shadow: none; }
.ok-discard-outline { color: #e0efce; font-size: 24px; background: #0b302650; border: 1px dashed #e5eccaac; }
.ok-discard-zone:disabled .ok-discard-outline { border-color: #aec4b357; color: #b0c8b9; }
.ok-discard-zone:is(.is-penalty,.drag-penalty) .ok-discard-outline { background: #654329; border-color: #ffc681; font-size: 0; }
.ok-discard-zone:is(.is-penalty,.drag-penalty) .ok-discard-outline::after { content: '+101'; font-size: 14px; color: #ffdaa9; font-weight: 700; }
.ok-center button:not(:disabled) small { color: #e1f7bd; font-weight: 650; }
.ok-center :is(.ok-stock, .ok-previous-tile):not(:disabled) { touch-action: none; cursor: grab; }
.ok-center .is-dragging > span:first-child { opacity: .3; }
.ok-center button:not(:disabled) > span:first-child { outline: 2px solid #c6eb9d; outline-offset: 4px; }
.ok-center button:hover:not(:disabled) > span:first-child, .ok-center button[aria-pressed='true'] > span:first-child {
  outline-color: #fff4ad;
  transform: translateY(-3px);
}
.okey-game .ok-discard-pile .ok-tile { --size: 26px; border-radius: 4px; border-bottom-width: 2px; }
.ok-discard-pile .ok-tile-seal { display: none; }

.ok-rack-section { margin-block-start: 18px; }
.ok-rack-tools { gap: 12px 20px; flex-wrap: wrap; margin-block-end: 12px; }
.ok-rack-count { font-size: 11px; color: var(--muted); }
.ok-rack-count strong { display: block; margin-bottom: 2px; color: var(--ink); font-size: 12px; font-weight: 650; }
.ok-penalties { color: light-dark(#934b0c, #ffc38d); font-size: 12px; }
.ok-auto-tools { gap: 6px; flex-wrap: wrap; margin-inline-start: auto; }
.ok-sort-tools { gap: 6px; }
.okey-game .ok-arrange { background: color-mix(in srgb, var(--hint) 12%, transparent); border-color: color-mix(in srgb, var(--hint) 38%, transparent); }
.okey-game .ok-rack-hint { color: var(--ink); font-size: 12px; margin-block: 6px 12px; }
.okey-game .ok-rack {
  display: grid;
  grid-template-columns: repeat(var(--rack-columns), minmax(0, 1fr));
  align-items: end;
  padding: 16px 17px 9px;
  gap: 11px 5px;
  background:
    repeating-linear-gradient(-3deg, #0000 0 3px, #5c31182b 4px, #f3b66d0c 5px 7px),
    linear-gradient(165deg, #9c6f46, #80502f 52%, #653f25);
  border: 1px solid #9c714c;
  border-bottom: 7px solid #4d311d;
  border-radius: 11px;
  box-shadow: inset 0 1px 0 #cc9f73, inset 0 -4px 0 #512e1e, 0 9px 14px #0003;
  container-type: inline-size;
}
.ok-rack .ok-tile {
  --size: min(70px, calc(100cqi / var(--rack-columns) - 4px));
  width: 100%;
  max-height: 103px;
  touch-action: none;
  cursor: grab;
  transition: transform .13s, box-shadow .13s;
}
.okey-game .ok-rack .ok-tile { width: 100%; }
.okey-game .ok-rack .ok-tile.is-grouped { border-bottom-color: #7fb58b; }
.okey-game .ok-rack .ok-tile.is-grouped::before {
  content: '';
  position: absolute;
  inset: 0 auto auto 50%;
  transform: translateX(-50%);
  width: 46%;
  height: 4px;
  border-radius: 0 0 4px 4px;
  background: #4a9261;
}
.ok-rack .ok-tile.just-drawn { box-shadow: 0 0 0 2px #ffc65d, 0 0 16px #ffce70bb; }
.ok-rack .ok-tile.selected {
  transform: translateY(-8px);
  outline: 2px solid #d0ff97;
  outline-offset: 1px;
  box-shadow: 0 9px 12px #0006;
}
.ok-rack .ok-tile.is-dragging { opacity: .24; }
.okey-game .is-drop-target { outline: 3px solid #ceff9b !important; outline-offset: 3px; }
.okey-game .ok-discard-zone.is-drop-target { background: #ceff9b14; }
.ok-drag-ghost {
  position: fixed;
  pointer-events: none;
  z-index: 10000;
  transform: translate(-50%,-65%) rotate(-5deg);
  box-shadow: 8px 15px 16px #0007;
}
.ok-selection-tools, .ok-joker-picker { flex-wrap: wrap; margin: 10px 0; gap: 6px; }
.ok-selection-tools > span { font-size: 12px; color: var(--muted); margin-right: auto; }
.ok-joker-picker { font-size: 12px; }
.ok-joker-picker select { min-width: 58px; background: var(--paper); color: var(--ink); border: 1px solid var(--line); padding: 8px; border-radius: 7px; }
.ok-draft-tray, .ok-open-melds {
  padding: 10px 12px;
  background: var(--paper);
  border: 1px solid var(--line);
  border-radius: 10px;
  margin: 12px 0;
}
.ok-open-melds h3 { font-size: 12px; font-weight: 550; color: var(--muted); margin-bottom: 6px; }
.ok-meld-rows, .ok-draft-tray { flex-wrap: wrap; gap: 7px 13px; }
.ok-meld-rows { max-height: 136px; overflow-y: auto; overscroll-behavior: contain; }
.ok-meld { gap: 2px; max-width: 100%; overflow-x: auto; padding: 4px 2px; }
.ok-meld-points { font-size: 12px; font-weight: 650; margin-inline-end: 4px; }
.okey-game .ok-meld .ok-tile { --size: 31px; border-bottom-width: 3px; border-radius: 4px; }
.okey-game .ok-extend, .okey-game .ok-remove { padding: 4px; min-width: 33px; font-size: 18px; }
.okey-game .ok-extend { border-style: dashed; }
.okey-game .ok-extend:not(:disabled), .okey-game .ok-extend.can-drop { color: var(--action-ink); background: var(--hint); opacity: 1; }
.okey-game .ok-remove { color: var(--muted); border-color: transparent; font-size: 20px; }
.ok-rack-section > :is(.ok-primary, .ok-indicator-action) { margin-block-start: 12px; }
.okey-game .ok-spectator { text-align: center; color: var(--muted); padding: 16px; font-size: 13px; }

@container okey (max-width: 675px) {
  .ok-player { gap: 6px; }
  .ok-player strong { font-size: 12px; }
  .ok-initial { width: 29px; font-size: 12px; }
  .ok-table { --rail-width: 94px; --rail-depth: 28px; }
  .ok-players .ok-player-score { font-size: 10px; }
  .ok-players .ok-player:is([data-side="left"],[data-side="right"]) .ok-score-divider { display: none; }
  .ok-players .ok-player:is([data-side="left"],[data-side="right"]) .ok-player-count { display: block; }
  .ok-rack-tools { gap: 9px 12px; }
  .ok-auto-tools { width: 100%; }
  .ok-sort-tools { display: contents; }
  .ok-auto-tools .ok-action { flex: 1 1 auto; padding: 9px 6px; min-height: 40px; }
  .ok-rack-count { display: flex; align-items: center; flex-wrap: wrap; gap: 4px 8px; margin-inline-start: auto; }
  .ok-rack-count strong { margin: 0; }
  .okey-game .ok-rack { padding: 14px 10px 10px; gap: 10px 4px; }
  .okey-game .ok-selection-tools .ok-action { padding: 8px; }
  .okey-game .ok-extend, .okey-game .ok-remove { min-width: 36px; min-height: 40px; }
}
@container okey (max-width: 555px) {
  .ok-heading { flex-wrap: wrap; gap: 7px; margin-block-end: 10px; }
  .ok-identity { margin-inline-end: auto; }
  .ok-turn { order: 1; min-width: calc(100% - 4px); margin-inline-start: 4px; font-size: 12px; }
  .ok-heading .ok-icon { width: 38px; min-height: 38px; }
  .ok-table {
    grid-template-areas: "far far far" "left play right" "near near near";
    padding: 14px 12px 17px;
    --rail-width: clamp(76px, 22cqi, 96px);
    --rail-depth: clamp(24px, 7cqi, 32px);
  }
  .ok-table:is([data-seats="3"], [data-seats="4"]) { --wing: clamp(51px, 18cqi, 80px); }
  .ok-table::before { inset: 5px 5px 8px; }
  .ok-table::after { inset: 10px 10px 13px; }
  .okey-game .ok-players .ok-player[data-side] { padding: 4px 0; gap: 5px; }
  .ok-players .ok-player-score { white-space: normal; text-wrap: balance; }
  .ok-rail { padding: 2px 3px; }
  .ok-rail i::after { border: none; background: #d4b783; }
  .ok-table:is([data-seats="3"], [data-seats="4"]) .ok-center {
    display: grid;
    grid-template-columns: repeat(6, minmax(0,1fr));
    gap: 13px 2px;
    margin: 9px 0;
  }
  .ok-center > :is(.ok-indicator, .ok-action) { grid-column: span 3; }
  .ok-center:has(.ok-discard-zone):has(.ok-previous-tile) .ok-action { grid-column: span 2; }
  .ok-center .ok-stock:last-child { grid-column: span 6; }
  .ok-table .ok-center .ok-action small { white-space: nowrap; }
  .ok-discard-pile { margin-inline-start: 0; }
  .okey-game .ok-discard-pile .ok-tile { --size: 19px; }
  .ok-center { gap: clamp(11px, 4.2cqi, 23px); margin-block: 20px 6px; }
  .ok-center small { font-size: 10px; }
  .ok-center .ok-tile, .ok-tile-back, .ok-discard-outline { --size: clamp(33px, 10.8cqi, 46px); }
  .ok-divider { display: none; }
  .ok-rack-section { margin-block-start: 12px; }
  .ok-rack-tools { gap: 10px 6px; margin-block-end: 10px; }
  .ok-rack-count { flex-direction: column; align-items: flex-end; gap: 1px; }
  .ok-auto-tools { gap: 5px; }
  .ok-auto-tools:has(> .ok-action:nth-child(5)) { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .okey-game .ok-rack { grid-template-columns: repeat(8, minmax(0, 1fr)); padding: 12px 6px 7px; gap: 10px 3px; }
  .okey-game .ok-rack .ok-tile { --size: calc(12.5cqi - 3px); border-radius: 5px; border-bottom-width: 3px; }
  .ok-rack .ok-tile.selected { transform: translateY(-6px); }
  .ok-selection-tools > span { width: 100%; }
  .ok-selection-tools .ok-action { flex: auto; font-size: 11px; min-height: 39px; }
  .ok-draft-tray, .ok-open-melds { padding: 8px; gap: 5px; }
  .okey-game .ok-meld .ok-tile { --size: 27px; }
  .ok-rack-section > .ok-primary { width: 100%; }
}
@container okey (min-width: 420px) and (max-width: 555px) {
  .okey-game[data-variant='okey101'] .ok-rack { grid-template-columns: repeat(11, minmax(0, 1fr)); }
  .okey-game[data-variant='okey101'] .ok-rack .ok-tile { --size: calc(100cqi / 11 - 3px); }
}
@container okey (max-width: 340px) {
  .okey-game .ok-heading { gap: 6px; flex-wrap: nowrap; margin-bottom: 6px; }
  .okey-game .ok-identity { flex-direction: column; align-items: start; gap: 0; }
  .ok-identity h2 { font-size: 15px; }
  .okey-game .ok-round { font-size: 10px; border: 0; padding: 0; }
  .okey-game .ok-heading .ok-icon { width: 33px; min-height: 33px; flex: none; }
  .okey-game .ok-turn { min-width: 0; max-width: none; order: 0; margin-inline-start: 0; font-size: 11px; padding-right: 0; }
  .ok-center { gap: 12px; }
  .ok-center small { font-size: 9px; }
  .ok-auto-tools .ok-action { padding-inline: 3px; font-size: 11px; }
  .okey-game .ok-rack { padding: 9px 5px 5px; gap: 8px 3px; }
}
@media (max-width: 555px) {
  body:is([data-app-kind='okey'], [data-app-kind='okey101']):not(.app-lobby-open) main { padding-block-start: 16px; }
}
@media (max-height: 640px) {
  .ok-table:not(.is-waiting) { padding-block: 17px 20px; }
  .ok-table .ok-center { margin-block: 10px 3px; }
  .ok-center .ok-tile, .ok-tile-back, .ok-discard-outline { --size: clamp(35px, 10cqi, 46px); }
  .ok-rack-section { margin-block-start: 10px; }
  .okey-game .ok-rack .ok-tile { max-height: 82px; }
}
@media (max-width: 555px) and (max-height: 640px) {
  body:is([data-app-kind='okey'], [data-app-kind='okey101']):not(.app-lobby-open) main { padding-block: 6px; }
  .ok-table:not(.is-waiting) { padding-block: 12px 14px; }
  .ok-table:is([data-seats="3"], [data-seats="4"]) .ok-center { margin-block: 6px; gap: 11px 2px; }
  .ok-table .ok-center :is(.ok-tile,.ok-tile-back,.ok-discard-outline) { --size: 32px; }
  .ok-rack-tools { gap: 6px; margin-bottom: 7px; }
}
/* In landscape the draw pile must still be within a short drag of both rows.
   Use the room's available height in the embedded view, and the viewport in
   standalone channels. The tools can sit beside the lower rack. */
@media (max-height: 570px) and (min-width: 556px) {
  body:is([data-app-kind='okey'], [data-app-kind='okey101']):not(.app-lobby-open) main { padding-block: 6px; }
  .okey-game[data-variant] { --short-room: 1; }
}
@container (max-height: 570px) and (min-width: 556px) {
  .okey-game[data-variant]:has(.ok-rack) { display: block; --short-room: 1; }
}
@container okey style(--short-room: 1) {
  .okey-game[data-variant] .ok-heading { margin: 0 0 5px; gap: 6px; }
  .okey-game[data-variant] .ok-heading .ok-icon { min-height: 29px; width: 31px; }
  .okey-game[data-variant] .ok-heading h2 { font-size: 17px; }
  .okey-game[data-variant] .ok-table:not(.is-waiting) {
    --rail-width: 74px;
    --rail-depth: 25px;
    padding: 11px 12px 15px;
  }
  .okey-game[data-variant] .ok-table::before { inset: 5px 5px 8px; }
  .okey-game[data-variant] .ok-table::after { inset: 9px 9px 12px; }
  .okey-game[data-variant] .ok-table .ok-player[data-side] { padding: 0; gap: 5px; }
  .okey-game[data-variant] .ok-initial { width: 24px; font-size: 11px; }
  .okey-game[data-variant] .ok-rail { padding: 2px; }
  .okey-game[data-variant] .ok-player strong { font-size: 11px; }
  .okey-game[data-variant] .ok-player-score { font-size: 10px; margin: 0; }
  .okey-game[data-variant] .ok-center { margin: 6px 0 1px; gap: 2.8cqi; }
  .okey-game[data-variant] .ok-center small { font-size: 10px; margin-top: 9px; max-width: none; }
  .okey-game[data-variant] .ok-center :is(.ok-tile,.ok-tile-back,.ok-discard-outline) { --size: 36px; }
  .okey-game[data-variant] .ok-center .ok-divider { display: none; }
  .okey-game[data-variant] .ok-rack-section {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(154px, 25%, 192px);
    gap: 5px 9px;
    margin-top: 6px;
  }
  .ok-rack-section > :not(.ok-rack, .ok-rack-tools) { grid-column: 1 / -1; }
  .okey-game[data-variant] .ok-rack-tools {
    grid-area: 1 / 2;
    align-self: start;
    justify-content: space-between;
    align-content: start;
    gap: 6px;
    margin: 0;
  }
  .okey-game[data-variant] .ok-rack-tools .ok-player { margin: 0; gap: 4px; }
  .okey-game[data-variant] .ok-rack-tools .ok-initial { display: none; }
  .okey-game[data-variant] .ok-rack-tools .ok-player-score { white-space: normal; }
  .okey-game[data-variant] .ok-rack-count { font-size: 10px; display: block; margin: 0; }
  .okey-game[data-variant] .ok-rack-count strong { margin: 0; font-size: 11px; }
  .okey-game[data-variant] .ok-auto-tools { width: 100%; display: grid; grid-template-columns: 1fr 1fr; gap: 4px; }
  .okey-game[data-variant] .ok-sort-tools { display: contents; }
  .okey-game[data-variant] .ok-auto-tools .ok-action { padding: 4px; min-height: 32px; font-size: 11px; }
  .okey-game[data-variant] .ok-rack {
    grid-area: 1 / 1;
    align-self: start;
    gap: 8px 3px;
    padding: 9px 7px 5px;
    border-bottom-width: 4px;
  }
  .okey-game[data-variant] .ok-rack .ok-tile {
    --size: min(43px, calc(100cqi / var(--rack-columns) - 3px));
    max-height: 54px;
    border-bottom-width: 3px;
  }
  .okey-game[data-variant] .ok-rack .ok-tile.selected { transform: translateY(-6px); }
}
@media (prefers-reduced-motion: reduce) { .okey-game * { transition: none !important; } }
`,za=`/* Generated by npm run sync:builtin-games from apps-examples/src/tavla.css */
body[data-app-kind='tavla']:not(.app-lobby-open) > header,
body[data-app-kind='tavla'] #error:empty { display: none; }
body[data-app-kind='tavla']:not(.app-lobby-open) > main {
  max-width: 1200px;
  padding: clamp(10px, 2.2vw, 28px);
  display: grid;
  align-items: center;
  min-height: 100svh;
}
.tv-game {
  --tv-text: var(--app-text, #f1f0ec);
  --tv-muted: var(--app-muted, #acb0b5);
  --tv-line: var(--app-border, #373b42);
  --tv-surface: var(--app-surface, #191d24);
  --tv-tint: var(--app-elevated, #282d34);
  --tv-mint: #ade6ce;
  --tv-brass: #f1c993;
  --tv-wood:
    repeating-linear-gradient(92deg, transparent 0 3px, #16090313 4px, #f4c8780b 5px, transparent 8px),
    linear-gradient(106deg, #8f5330, #56301e 42%, #855035 76%, #502a1b);
  width: 100%;
  min-width: 0;
  max-width: min(1120px, max(792px, calc((100svh - 206px) * 1.4 + 254px)));
  margin: auto;
  container: tavla / inline-size;
  font: 450 14px/1.45 Inter, system-ui, sans-serif;
  font-variant-numeric: tabular-nums;
  color: var(--tv-text);
}
.tv-game *, .tv-game *::before, .tv-game *::after { box-sizing: border-box; }
.tv-game :is(h2, p) { margin: 0; }
.tv-game .tv-action {
  appearance: none;
  display: inline-flex;
  justify-content: center;
  align-items: center;
  gap: 9px;
  border-radius: 9px;
  border: 1px solid var(--tv-line);
  padding: 8px 14px;
  background: var(--tv-surface);
  color: var(--tv-text);
  font: inherit;
  font-size: 13px;
  line-height: 1.3;
  cursor: pointer;
}
.tv-game .tv-action:where(:not(.tv-cell)):hover:enabled { background: var(--tv-tint); }
.tv-game .tv-action:disabled { opacity: .55; cursor: default; }
.tv-game .tv-action:focus-visible, .tv-rules summary:focus-visible { outline: 2px solid #55c8a3; outline-offset: 2px; }
.tv-game .tv-quiet { border-color: transparent; background: transparent; color: var(--tv-muted); }
.tv-game .tv-danger, .tv-game .tv-danger:hover:enabled { background: #953733; color: white; }
.tv-tools, .tv-title, .tv-player, .tv-counts, .tv-shortcuts, .tv-recap-plays, .tv-dice {
  display: flex;
  align-items: center;
  gap: 10px;
}
.tv-tools { gap: 5px; flex-wrap: wrap; padding-bottom: 12px; border-bottom: 1px solid var(--tv-line); }
.tv-tools .tv-title { margin-right: auto; font-size: 20px; font-weight: 620; letter-spacing: -.035em; }
.tv-title .tv-die { width: 22px; background: var(--tv-brass); transform: rotate(-12deg); box-shadow: inset 0 0 0 1px #fff4, 0 2px #895f41; }
.tv-mode, .tv-warning, .tv-counts { color: var(--tv-muted); font-size: 12px; font-weight: 470; letter-spacing: normal; }
.tv-game .tv-notice, .tv-game .tv-retry { margin: 12px 0 0; font-size: 13px; }
.tv-layout { display: grid; grid-template-columns: minmax(0, 1fr) 226px; align-items: start; gap: 28px; }
.tv-playing { min-width: 0; }
.tv-player { min-height: 48px; padding-inline: 2px; user-select: none; }
.tv-player .tv-checker { width: 22px; font-size: 0; box-shadow: inset 0 1px #ffffff5c, 0 1px 3px #0005; }
.tv-player .tv-checker::before { border-width: 1px; }
.tv-name, .tv-recap-heading { min-width: 0; white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.tv-name { font-size: 14px; font-weight: 570; }
.tv-turn { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; font-weight: 570; }
.tv-turn::before { content: ''; width: 6px; height: 6px; border-radius: 50%; background: #55c8a3; }
.tv-counts { margin-left: auto; flex: none; gap: 14px; }
.tv-counts span + span { padding-left: 14px; border-left: 1px solid var(--tv-line); }

/* A single grid keeps each full point a hit target, even between checkers. */
.tv-board {
  position: relative;
  isolation: isolate;
  container-type: inline-size;
  width: 100%;
  aspect-ratio: 1.4;
  padding: 1.5%;
  border-radius: 2.5% / 3.5%;
  user-select: none;
  -webkit-user-select: none;
  -webkit-tap-highlight-color: transparent;
  background:
    linear-gradient(0deg, #240f0770, transparent 4% 94%, #eab77a38),
    repeating-linear-gradient(1deg, #fbcea911 0 1px, #421b1112 2px 4px, transparent 5px 7px),
    linear-gradient(110deg, #a6643b, #61341c 35%, #975935 62%, #6d381f 94%, #a26540);
  box-shadow: 0 1px 0 #be855f inset, 0 0 0 1px #61331c, 0 4px 0 #472213, 0 14px 22px -10px #000a;
}
.tv-field {
  width: 100%;
  height: 100%;
  position: relative;
  display: grid;
  grid-template-columns: repeat(14, minmax(0, 1fr));
  grid-template-rows: 47% 6% 47%;
  border-radius: .8cqi;
  background:
    repeating-linear-gradient(53deg, transparent 0 2px, #f8ffe908 2px 3px, transparent 3px 5px),
    radial-gradient(ellipse at 48% 50%, #286359, #194940 79%, #10332e);
  box-shadow: 0 0 0 1px #d3985b, 0 .8cqi 2.2cqi #0e0a0699 inset, 0 0 0 .35cqi #170d0880 inset;
}
.tv-field::before, .tv-field::after {
  content: '';
  position: absolute;
  inset-block: 0;
  left: calc(100% / 14 * 6);
  width: calc(100% / 14);
  background: var(--tv-wood);
  box-shadow: inset 1px 0 #f1b87988, inset -1px 0 #f1b87955, .4cqi 0 .6cqi #180c0588, -.4cqi 0 .6cqi #180c0550;
}
.tv-field::after { left: auto; right: 0; border-radius: 0 .8cqi .8cqi 0; }
.tv-flipped .tv-field::before { left: 50%; }
.tv-flipped .tv-field::after { right: auto; left: 0; border-radius: .8cqi 0 0 .8cqi; }
.tv-game .tv-board .tv-cell {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: flex-start;
  gap: 0;
  position: relative;
  min-width: 0;
  min-height: 0;
  background: transparent;
  padding: 0;
  opacity: 1;
  border: 0;
  border-radius: .55cqi;
  cursor: default;
  z-index: 1;
}
.tv-game .tv-board .tv-row-1, .tv-row-1 .tv-stack { flex-direction: column-reverse; }
.tv-coordinate {
  display: grid;
  place-items: center;
  width: 100%;
  height: 3.15cqi;
  color: #f7e7ccdf;
  font-size: clamp(9px, 1.65cqi, 13px);
  font-weight: 560;
  line-height: 1;
  flex: none;
  pointer-events: none;
  position: relative;
}
.tv-point::before {
  content: '';
  position: absolute;
  inset: 2.94cqi .23cqi 8%;
  background: linear-gradient(#f5dcc1, #e8c69b);
  clip-path: polygon(0 0, 100% 0, 50% 100%);
  box-shadow: 0 .45cqi .45cqi #472c2240 inset;
}
.tv-point.tv-even::before { background: linear-gradient(#be6443, #db8157); }
.tv-row-1.tv-point::before { inset-block: 8% 2.94cqi; transform: rotate(180deg); }
.tv-board .tv-bar::after {
  content: '';
  position: absolute;
  top: 20%;
  width: 100%;
  height: 8.8%;
  background: radial-gradient(circle at 16% 50%, #603f2777 0 .25cqi, transparent .32cqi),
    radial-gradient(circle at 84% 50%, #603f2777 0 .25cqi, transparent .32cqi),
    linear-gradient(90deg, #a77842, #eecf86 40%, #987038 49%, #705127 50%, #e4bd72 55%, #b48846);
  box-shadow: 0 1px 2px #27160b;
  z-index: -1;
}
.tv-board .tv-row-1.tv-bar::after { top: auto; bottom: 20%; }
.tv-tray::before {
  content: '';
  position: absolute;
  inset: 3cqi .7cqi 0;
  border-radius: .75cqi;
  background: linear-gradient(90deg, #26140f, #41261a 48%, #2b1712);
  box-shadow: inset 0 .6cqi .75cqi #160903, 0 1px #d28c53ad;
}
.tv-row-1.tv-tray::before { inset-block: 0 3cqi; }
.tv-stack {
  display: flex;
  align-items: center;
  flex-direction: column;
  flex: none;
  gap: .17cqi;
  pointer-events: none;
}
.tv-checker {
  position: relative;
  display: grid;
  flex: none;
  place-items: center;
  width: 5.72cqi;
  aspect-ratio: 1;
  border-radius: 50%;
  color: var(--tv-digit);
  background: radial-gradient(circle at 32% 23%, var(--tv-shine) 0%, var(--tv-main) 51%, var(--tv-edge) 96%);
  box-shadow: inset 0 .17cqi .2cqi #ffffff85, inset 0 -.25cqi .26cqi #16090039, 0 .25cqi 0 var(--tv-base), 0 .48cqi .46cqi #090c0a85;
  font: 750 max(8px, 2.25cqi)/1 Inter, system-ui, sans-serif;
}
.tv-color-0 { --tv-shine: #fffef5; --tv-main: #f8eace; --tv-edge: #d1ac79; --tv-base: #98714d; --tv-digit: #573824; }
.tv-color-1 { --tv-shine: #45526b; --tv-main: #202c40; --tv-edge: #0c111d; --tv-base: #080b14; --tv-digit: #ffeccd; }
.tv-checker::before {
  content: '';
  position: absolute;
  inset: 13%;
  border-radius: 50%;
  border: .22cqi solid #090d1736;
  box-shadow: 0 .12cqi .14cqi #fff3, inset 0 .12cqi .14cqi #0002;
}
.tv-board .tv-tray .tv-checker {
  width: 5cqi;
  height: 1.61cqi;
  aspect-ratio: auto;
  border-radius: .39cqi;
}
.tv-tray .tv-checker::before { display: none; }
.tv-board .tv-bar .tv-checker, .tv-board .tv-tray .tv-stack { margin-block: .2cqi; }
.tv-arrival .tv-coordinate { color: #fff; font-weight: 800; background: #8fd3b438; }
.tv-game .tv-board .tv-source { cursor: grab; touch-action: none; }
.tv-source .tv-checker:last-child {
  outline: max(1.6px, .31cqi) solid #93fad3;
  outline-offset: .12cqi;
}
.tv-game .tv-board .tv-target { cursor: pointer; background: #75fcc632; box-shadow: inset 0 0 0 .22cqi #94fadaab; }
.tv-game .tv-board .tv-hit { background: #f4907d33; box-shadow: inset 0 0 0 .22cqi #ffab95; }
.tv-board .tv-cell:focus-visible { outline-offset: -.28cqi; outline-color: #fff8d7; z-index: 2; }
.tv-game .tv-board .tv-selected { background: #ffd97530; }
.tv-selected .tv-checker:last-child { outline-color: #ffe189; outline-width: max(2px, .49cqi); }
.tv-lifted .tv-checker:last-child { opacity: .37; }
.tv-board .tv-ghost {
  position: absolute;
  transform: translate(-50%, -50%) scale(1.1);
  pointer-events: none;
  filter: drop-shadow(0 .8cqi .6cqi #0007);
  z-index: 5;
}
.tv-destination {
  position: absolute;
  display: none;
  bottom: 5%;
  place-items: center;
  width: 5.25cqi;
  aspect-ratio: 1;
  border-radius: 50%;
  color: #14342b;
  background: #a0ffdc;
  box-shadow: inset 0 0 0 .25cqi #f3fff8, 0 .14cqi .6cqi #0008;
  font-size: max(10px, 2.5cqi);
  font-weight: 770;
  line-height: 1;
  pointer-events: none;
}
.tv-row-1 .tv-destination { bottom: auto; top: 5%; }
.tv-tray .tv-destination { font-size: 2cqi; }
.tv-target .tv-destination { display: grid; }
.tv-hit .tv-destination { background: #ffc2a7; color: #57281e; }
.tv-game .tv-board .tv-hover { box-shadow: inset 0 0 0 .48cqi #fff6d7; }
.tv-hover .tv-destination { transform: scale(1.16); }
@media (hover: hover) {
  .tv-game .tv-board .tv-source:hover { box-shadow: inset 0 0 0 .22cqi #a8edd09c; }
  .tv-target:hover .tv-destination { transform: scale(1.15); }
}

.tv-panel { display: flex; flex-direction: column; gap: 17px; min-width: 0; padding-top: 48px; }
.tv-current { min-width: 0; }
.tv-status { display: block; font-size: 20px; font-weight: 620; line-height: 1.25; letter-spacing: -.035em; overflow-wrap: anywhere; }
.tv-your-turn { display: flex; align-items: center; gap: 9px; }
.tv-your-turn::before { content: ''; width: 8px; height: 8px; border-radius: 50%; background: #55c8a3; box-shadow: 0 0 0 5px #55c8a31c; }
.tv-game .tv-hint { margin-top: 6px; font-size: 13px; color: var(--tv-muted); line-height: 1.55; overflow-wrap: anywhere; }
.tv-opening, .tv-recap-heading { color: var(--tv-muted); font-size: 12px; }
.tv-game .tv-primary, .tv-game .tv-choice {
  background: var(--tv-mint);
  color: #173b30;
  font-weight: 660;
  min-height: 44px;
  border-color: #7ccfb2;
}
.tv-game :is(.tv-primary, .tv-choice):hover:enabled { background: #d1fae8; }
.tv-shortcuts:empty { display: none; }
.tv-shortcuts { flex-wrap: wrap; gap: 6px; }
.tv-game .tv-choice { flex: 1; font-size: 13px; min-height: 40px; white-space: nowrap; padding: 7px 8px; gap: 6px; }
.tv-dice { display: flex; align-items: center; gap: 11px; padding: 5px 2px; }
.tv-die {
  display: grid;
  flex: none;
  width: 20px;
  aspect-ratio: 1;
  padding: .16em;
  border-radius: 23%;
  background: linear-gradient(132deg, #fffef9, #e7d6b3);
  box-shadow: 0 .055em 0 #ab8c66, 0 .1em .14em #0004, inset 0 1px #fff8;
  grid-template-columns: repeat(3, 1fr);
  grid-template-rows: repeat(3, 1fr);
  place-items: center;
  font-size: 20px;
}
.tv-pip { width: 77%; aspect-ratio: 1; background: #2c2b32; border-radius: 50%; }
.tv-dice .tv-die { width: 55px; font-size: 55px; transform: rotate(-6deg); }
.tv-dice .tv-die:nth-child(even) { transform: rotate(7deg); }
.tv-dice.tv-double .tv-die { width: 43px; font-size: 43px; }
.tv-dice .tv-spent { opacity: .4; transform: none; }
.tv-new-roll .tv-die { animation: tv-throw .34s cubic-bezier(.22, .8, .35, 1); }
@keyframes tv-throw { from { opacity: .3; transform: translateY(-7px) rotate(75deg) scale(.9); } }
.tv-recap { min-width: 0; border-top: 1px solid var(--tv-line); padding-top: 15px; }
.tv-recap-heading { display: block; }
.tv-recap-plays { margin-top: 8px; gap: 6px; flex-wrap: wrap; font-size: 12px; }
.tv-recap-plays .tv-die { width: 18px; font-size: 18px; }
.tv-recap-plays span:not(.tv-die) { border-radius: 6px; background: var(--tv-surface); padding: 4px 7px; white-space: nowrap; }
.tv-rules { border-top: 1px solid var(--tv-line); color: var(--tv-muted); font-size: 12px; }
.tv-rules summary { padding: 15px 0; color: var(--tv-text); cursor: pointer; font-size: 13px; }
.tv-game .tv-rules p { margin-bottom: 10px; line-height: 1.55; }
@container tavla (max-width: 785px) {
  .tv-layout { grid-template-columns: minmax(0, 1fr); gap: 0; }
  .tv-tools { padding-bottom: 8px; }
  .tv-player { min-height: 43px; }
  .tv-panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 10px 14px;
    padding-top: 14px;
    border-top: 1px solid var(--tv-line);
    align-items: center;
    align-content: start;
    /* Reserve the shortcut row so choosing a point doesn't recenter the board. */
    min-height: clamp(0px, 100svh - 72cqi - 180px, 240px);
  }
  .tv-current { grid-column: 1; }
  .tv-opening, .tv-shortcuts, .tv-recap, .tv-rules { grid-column: 1/-1; }
  .tv-status { font-size: 17px; }
  .tv-game .tv-hint { margin-top: 5px; font-size: 12px; }
  .tv-dice { gap: 8px; }
  .tv-dice .tv-die { width: 42px; font-size: 42px; }
  .tv-dice.tv-double .tv-die { width: 31px; font-size: 31px; }
  .tv-recap { display: flex; flex-wrap: wrap; align-items: center; gap: 9px 12px; padding-top: 12px; }
  .tv-recap-plays { margin: 0; }
  .tv-counts { font-size: 11px; gap: 9px; }
  .tv-counts span + span { padding-left: 9px; }
  .tv-name { font-size: 13px; }
  .tv-title .tv-die { width: 19px; font-size: 19px; }
  .tv-tools .tv-title { font-size: 18px; }
}
@container tavla (max-width: 410px) {
  .tv-player { gap: 7px; }
  .tv-player .tv-checker { width: 17px; }
  .tv-counts { gap: 7px; }
  .tv-counts span + span { padding-left: 7px; }
  .tv-turn { font-size: 0; gap: 0; }
  .tv-panel { column-gap: 9px; }
  .tv-dice.tv-double { display: grid; grid-template-columns: auto auto; gap: 6px; }
  .tv-dice.tv-double .tv-die { width: 27px; font-size: 27px; }
  .tv-tools .tv-action { padding-inline: 10px; }
  .tv-mode { font-size: 11px; }
  .tv-tray .tv-destination { font-size: max(8px, 2.45cqi); }
}
@container tavla (max-width: 340px) {
  .tv-player { min-height: 39px; }
  .tv-panel { min-height: clamp(0px, 100svh - 72cqi - 143px, 240px); }
  .tv-rules summary { padding: 10px 0; }
}
@media (orientation: landscape) and (max-height: 590px), (orientation: landscape) and (max-width: 829px) {
  body[data-app-kind='tavla']:not(.app-lobby-open) > main { padding: 8px 12px; }
  .tv-game { max-width: max(510px, calc((100svh - 134px) * 1.4 + 186px)); }
  @container tavla (min-width: 500px) {
    .tv-layout { grid-template-columns: minmax(0, 1fr) 170px; gap: 16px; }
    .tv-player { min-height: 34px; gap: 6px; }
    .tv-player .tv-checker { width: 17px; }
    .tv-name { font-size: 12px; }
    .tv-turn { font-size: 0; gap: 0; }
    .tv-tools { padding-bottom: 5px; }
    .tv-tools .tv-action { padding: 7px 12px; }
    .tv-panel { display: flex; align-items: stretch; gap: 10px; border: 0; padding-top: 24px; }
    .tv-status { font-size: 16px; }
    .tv-game .tv-hint, .tv-opening { font-size: 11px; }
    .tv-recap { flex-direction: column; align-items: start; gap: 5px; padding-top: 8px; }
    .tv-recap-plays { font-size: 10px; gap: 3px; }
    .tv-dice { gap: 7px; }
    .tv-dice .tv-die { width: 35px; font-size: 35px; }
    .tv-dice.tv-double .tv-die { width: 30px; font-size: 30px; }
    .tv-game .tv-choice { font-size: 11px; padding: 6px; gap: 4px; }
    .tv-rules summary { padding: 8px 0; }
  }
}
@media (prefers-reduced-motion: reduce) {
  .tv-new-roll .tv-die { animation: none; }
}
`,qa=`/* Generated by npm run sync:builtin-games from apps-examples/src/renk.css */
html > body[data-app-kind='renk']:not(.app-lobby-open) {
  min-height: 100svh;
  background: #0c141d;
  color: #edf5f8;
}
body[data-app-kind='renk'] > header,
body[data-app-kind='renk'] #error:empty { display: none; }
html > body[data-app-kind='renk']:not(.app-lobby-open) main {
  min-height: 100svh;
  display: flex;
  align-items: center;
  max-width: 1100px;
  padding: clamp(8px, 2.6vw, 28px);
}

.rr-game {
  --rr-text: #edf5f8;
  --rr-dim: #a2b4c5;
  --rr-mint: #76e8cf;
  position: relative;
  isolation: isolate;
  container-type: inline-size;
  width: 100%;
  max-width: 980px;
  min-width: 0;
  margin-inline: auto;
  color-scheme: dark;
  color: var(--rr-text);
  font: 500 14px/1.45 Inter, ui-sans-serif, system-ui, sans-serif;
  font-variant-numeric: tabular-nums;
  user-select: none;
  -webkit-tap-highlight-color: transparent;
}
.rr-game, .rr-game * { box-sizing: border-box; }
.rr-game :is(h1,h2,p,ol) { margin: 0; }
.rr-game svg { display: block; pointer-events: none; }
.rr-game button {
  appearance: none;
  margin: 0;
  padding: 0;
  border: 0;
  color: inherit;
  background: none;
  font: inherit;
  touch-action: manipulation;
  cursor: pointer;
}
.rr-game button:disabled { opacity: 1; cursor: default; }
.rr-game button:focus-visible { outline: 2px solid #fff; outline-offset: 4px; }
.rr-icon { width: 1.35em; height: 1.35em; flex: none; }
.rr-heading, .rr-controls, .rr-count, .rr-details, .rr-self,
.rr-game .rr-tool, .rr-game .rr-primary { display: flex; align-items: center; }
.rr-heading { gap: 10px; padding: 0 2px 14px; }

.rr-heading h1 {
  flex: 1;
  font-size: clamp(18px, 3cqw, 24px);
  font-weight: 760;
  line-height: 1.15;
  letter-spacing: -.045em;
}
.rr-game .rr-tool, .rr-game .rr-primary {
  justify-content: center;
  gap: 7px;
  min-height: 40px;
  padding-inline: 14px;
  border-radius: 10px;
  font-size: 13px;
  font-weight: 590;
  transition: background-color .15s, color .15s;
}
.rr-game .rr-tool { color: #c4d1de; background: #a2cced0c; }
.rr-game .rr-tool:hover:enabled, .rr-game .rr-tool[aria-expanded='true'] { background: #a2cced1e; color: #fff; }
.rr-game .rr-exit { width: 40px; padding: 0; }
.rr-exit .rr-icon { width: 22px; height: 22px; }
.rr-game .rr-primary { color: #0b292b; background: var(--rr-mint); font-weight: 690; }
.rr-game .rr-primary:hover:enabled { background: #a0ffe8; }
.rr-game :is(.rr-tool,.rr-primary):disabled { opacity: .50; }
.rr-game .rr-help {
  padding: 15px 18px 15px 34px;
  border-radius: 12px;
  margin-bottom: 16px;
  background: #172431;
  color: #d6e3e9;
  font-size: 13px;
  line-height: 1.55;
}
.rr-help li::marker { font-weight: 700; color: var(--rr-mint); }
.rr-help li + li { margin-top: 6px; }
.rr-game .rr-notice { padding: 10px; color: #d5e0e5; font-size: 13px; text-align: center; overflow-wrap: anywhere; }
.rr-game .rr-retry { margin: 10px auto; }
.rr-badge { position: relative; width: 34px; height: 31px; }
.rr-badge i {
  position: absolute;
  left: 7px;
  top: 2px;
  width: 19px;
  height: 26px;
  display: grid;
  place-items: center;
  border: 1.5px solid #0c141d;
  border-radius: 4px;
  background: #ff7867;
  color: #081b24;
  font-size: 16px;
  font-weight: 850;
  font-style: normal;
  transform: translate(-6px, 2px) rotate(-17deg);
}
.rr-badge i:nth-child(2) { transform: none; background: #ffd36a; }
.rr-badge i:last-child { transform: translate(6px, 2px) rotate(14deg); background: #39d7c6; }

/* Each face uses its own width for the corner, value and effect label.
   A dragged card therefore retains the same proportions as its source. */
.rr-face, .rr-back {
  display: block;
  position: relative;
  width: 100%;
  aspect-ratio: 100 / 142;
  border-radius: 12% / 8.45%;
  overflow: hidden;
  isolation: isolate;
  pointer-events: none;
}
.rr-face {
  --rr-ink: #122039;
  container-type: inline-size;
  color: var(--rr-ink);
  background:
    linear-gradient(136deg, #fff4 0%, #fff0 38%),
    linear-gradient(34deg, #0715360c 0% 19%, transparent 19% 23%, #0715360a 23% 28%, transparent 28%),
    var(--rr-tone);
  box-shadow: 0 1px 0 #eefbff, 0 3px #0006, 0 6px 14px #06131d40;
}
.rr-face::before, .rr-back::before {
  content: '';
  position: absolute;
  inset: 0;
  background-image: radial-gradient(#fffc 15%, transparent 17%);
  background-size: 7% 4.93%;
  mask-image: linear-gradient(30deg, #000, transparent 31% 69%, #000);
  opacity: .52;
}
.rr-face::after, .rr-back::after {
  content: '';
  position: absolute;
  inset: 2.3% 3.25%;
  border: max(1px, 1.5cqw) solid #ffffffa8;
  border-radius: 9% / 6.34%;
}
.rr-corner, .rr-stamp, .rr-value, .rr-print, .rr-effect {
  position: absolute;
  line-height: 1;
}
.rr-corner { top: 6%; left: 9%; font-size: 19cqw; font-weight: 830; }
.rr-face .rr-stamp { top: 6%; right: 8%; width: 19cqw; height: 19cqw; }
.rr-value {
  top: 45%;
  left: 50%;
  transform: translate(-50%, -50%);
  font-size: 86cqw;
  font-weight: 890;
  text-shadow: 0 2.5cqw #ffffff75;
}
.rr-print, .rr-effect {
  left: 7%;
  right: 7%;
  bottom: 6%;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 3cqw;
  height: 19%;
}
.rr-print { font-size: clamp(9px, 13cqw, 17px); font-weight: 720; }
.rr-effect {
  border-radius: 7cqw;
  color: #f8fbff;
  background: var(--rr-ink);
  font-size: clamp(10px, 16cqw, 19px);
  font-weight: 720;
}
.rr-effect .rr-icon { width: 19cqw; height: 19cqw; }
@container (max-width: 60px) {
  .rr-effect { left: 5%; right: 5%; bottom: 5%; height: 22%; gap: 1px; letter-spacing: -.03em; }
  .rr-print { font-size: 8px; letter-spacing: -.02em; }
}
.rr-back {
  container-type: inline-size;
  display: grid;
  place-items: center;
  background:
    repeating-conic-gradient(from 20deg, #f3ddbc15 0 6deg, transparent 6deg 12deg),
    radial-gradient(circle, #4c4b88 0, #25294f 76%);
  box-shadow: 0 0 0 1px #e4e2ee, 0 3px 6px #04111875;
}
.rr-back::after { inset: 4% 5.7%; border-color: #e9e5ff8c; }
.rr-back .rr-icon {
  width: 55%;
  height: auto;
  border-radius: 50%;
  padding: 8%;
  background: #262648;
  border: 1px solid #efcf8a;
  color: #ffdf94;
}
.rr-back .rr-icon path { fill: currentColor; }
.rr-board {
  --rr-top: clamp(90px, 13.5cqw, 132px);
  --rr-pile: calc(var(--rr-top) * .79);
  --rr-small: clamp(23px, 3.65cqw, 36px);
  --rr-side: clamp(76px, 18cqw, 172px);
  --rr-space: clamp(10px, 1.8cqw, 18px);
  position: relative;
  isolation: isolate;
  display: grid;
  grid-template-columns: var(--rr-side) minmax(0, 1fr) var(--rr-side);
  grid-template-areas:
    'far far far'
    'left middle right'
    'near near near'
    'status status status'
    'start start start';
  place-items: center;
  align-content: center;
  column-gap: var(--rr-space);
  min-width: 0;
  padding: 20px 14px 18px;
  border: 1px solid #5fa59994;
  border-radius: 26px;
  background:
    radial-gradient(ellipse at 48% 48%, #258a7d, transparent 72%),
    linear-gradient(115deg, #0a4246, #105a54 48%, #0c4449);
  box-shadow: inset 0 0 55px #041f2c55, inset 0 1px #d8f9f61f, 0 4px #082528;
}
.rr-board::before, .rr-board::after {
  content: '';
  position: absolute;
  z-index: -1;
  inset: 7px;
  border-radius: 20px;
  pointer-events: none;
}
.rr-board::before {
  background:
    linear-gradient(45deg, #cff9ed0a 25%, transparent 25% 75%, #cff9ed0a 75%),
    linear-gradient(-45deg, #cff9ed0a 25%, transparent 25% 75%, #cff9ed0a 75%);
  background-size: 38px 38px;
  mask-image: linear-gradient(90deg, #000, transparent 42% 58%, #000);
}
.rr-board::after { border: 1px dashed #c5fcda3d; }
.rr-board.rr-dropping::after { border: 2px solid #ffdf94; }
.rr-rivals, .rr-wait-seats { display: contents; }
.rr-board [data-side='0'] { grid-area: near; margin-top: var(--rr-space); }
.rr-board [data-side='1'] { grid-area: right; }
.rr-board [data-side='2'] { grid-area: far; margin-bottom: var(--rr-space); }
.rr-board [data-side='3'] { grid-area: left; }
.rr-seat {
  display: flex;
  flex-direction: column;
  align-items: center;
  min-width: 0;
  width: min(100%, 270px);
  text-align: center;
  gap: 6px;
}
.rr-seat[data-side='0'] { flex-direction: column-reverse; }
.rr-details { justify-content: center; gap: 8px; min-width: 0; max-width: 100%; }
.rr-name { font-weight: 640; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.rr-count {
  gap: 4px;
  min-height: 22px;
  padding-inline: 6px;
  border-radius: 6px;
  color: #f0faf5;
  background: #092e358c;
  font-size: 12px;
}
.rr-count .rr-icon { width: 13px; height: 13px; }
.rr-seat[aria-current] .rr-name { color: #ffdb87; }
.rr-seat[aria-current] .rr-name::before { content: '●'; margin-right: .5em; font-size: .78em; }
/* The fan turns towards its owner. The name and count stay upright. */
.rr-fan-space {
  display: grid;
  place-items: center;
  flex: none;
  width: calc(var(--rr-small) * 4.6);
  height: calc(var(--rr-small) * 1.94);
}
.rr-seat:is([data-side='1'], [data-side='3']) .rr-fan-space {
  width: calc(var(--rr-small) * 1.94);
  height: calc(var(--rr-small) * 4.6);
}
.rr-fan {
  grid-area: 1/1;
  display: flex;
  justify-content: center;
  justify-self: center;
  width: 0;
  height: calc(var(--rr-small) * 1.42);
}
.rr-seat[data-side='1'] .rr-fan { transform: rotate(-90deg); }
.rr-seat[data-side='2'] .rr-fan { transform: rotate(180deg); }
.rr-seat[data-side='3'] .rr-fan { transform: rotate(90deg); }
.rr-fan .rr-back { width: var(--rr-small); flex: none; transform-origin: center bottom; }
.rr-fan .rr-back + .rr-back { margin-left: calc(var(--rr-small) * -.51); }
.rr-warning, .rr-duet {
  border: 1px solid #fff2c7;
  background: #ffe181;
  color: #342508;
  font-size: 12px;
  font-weight: 810;
  white-space: nowrap;
  box-shadow: 0 3px 8px #07102447;
}
.rr-warning { padding: 4px 8px; border-radius: 8px; }
.rr-details .rr-warning { flex: none; padding: 2px 6px; font-size: 11px; }
.rr-table {
  grid-area: middle;
  width: min(100%, 620px);
  min-width: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) var(--rr-top) minmax(0, 1fr);
  align-items: center;
  justify-items: center;
  gap: 12px;
}
.rr-game .rr-deck, .rr-direction {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  min-width: 0;
  max-width: 100%;
  gap: 5px;
  border-radius: 9px;
  color: #e0f4ee;
}
.rr-stack {
  display: block;
  width: var(--rr-pile);
  aspect-ratio: 100 / 142;
  margin-bottom: 12px;
  border-radius: 12% / 8.45%;
}
.rr-stack:empty { outline: 2px dashed #a7dbc586; }
.rr-stack .rr-back {
  box-shadow: 0 0 0 2px #eeeafc, 0 3px 0 2px #262648, 0 4px 0 2px #d5d4ed,
    0 6px 0 2px #262648, 0 7px 0 2px #d5d4ed, 0 13px 20px #04232b6e;
}
.rr-deck:enabled .rr-stack { outline: 3px solid #ffe08d; outline-offset: 5px; }
.rr-deck:enabled .rr-caption { color: #ffdf94; font-weight: 800; }
.rr-caption { font-size: clamp(11px, 1.65cqw, 14px); font-weight: 560; }
.rr-game .rr-open { width: 100%; border-radius: 12% / 8.45%; box-shadow: 0 13px 22px #041b2266; }
.rr-game .rr-open.rr-match { outline: 3px solid #fff0ba; outline-offset: 5px; }
.rr-direction .rr-icon { width: clamp(36px, 6.4cqw, 65px); height: auto; color: #c6ffec; }
.rr-direction .rr-reversed { transform: scaleX(-1); }
.rr-direction .rr-caption { color: #d4eee7; }
.rr-direction .rr-name { max-width: 100%; font-size: clamp(13px, 2cqw, 17px); }
.rr-status {
  grid-area: status;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 12px;
  margin-top: var(--rr-space);
  min-width: 0;
  max-width: 100%;
  text-align: center;
}
.rr-status h2 {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 100%;
  font-size: clamp(16px, 2.25cqw, 20px);
  font-weight: 720;
  line-height: 1.25;
  letter-spacing: -.03em;
  overflow-wrap: anywhere;
}
.rr-status.rr-mine h2 { color: #ffe08d; }
.rr-status p { color: #e8f5ee; font-size: clamp(12px, 1.65cqw, 14px); overflow-wrap: anywhere; }
.rr-waiting { min-height: 350px; padding-block: 26px; }
.rr-waiting .rr-status { flex-direction: column; gap: 4px; }
.rr-waiting > .rr-primary { grid-area: start; margin-top: var(--rr-space); }
.rr-sample { grid-area: middle; display: flex; justify-content: center; margin-block: 15px; }
.rr-sample .rr-face { width: clamp(46px, 10cqw, 98px); }
.rr-sample .rr-face:first-child { transform: rotate(-16deg) translateX(18%); }
.rr-sample .rr-face:nth-child(2) { z-index: 1; transform: translateY(-12%); }
.rr-sample .rr-face:last-child { transform: rotate(16deg) translateX(-18%); }
.rr-wait-seats span { max-width: 100%; padding: 6px 10px; border-radius: 7px; background: #062b344f; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
.rr-wait-seats .rr-empty { border: 1px dashed #9adcca66; background: none; color: #bfded5; }
.rr-controls { gap: 8px; min-height: 44px; margin: 14px 2px 10px; }
.rr-self { gap: 8px; margin-right: auto; }
.rr-self strong:not(.rr-warning) { font-size: 16px; letter-spacing: -.035em; }
.rr-self > span { color: var(--rr-dim); font-size: 13px; }
.rr-playable { color: var(--rr-mint); font-size: 13px; }
.rr-controls .rr-primary { min-width: 84px; }
.rr-game > .rr-rules { margin: 12px auto 0; }
.rr-game .rr-controls .rr-rules { width: 40px; padding: 0; flex: none; }
.rr-game .rr-controls .rr-rules .rr-icon { display: block; width: 21px; height: 21px; }
.rr-hand {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  align-content: center;
  gap: clamp(10px, 1.8cqw, 18px);
  justify-content: center;
  padding: 8px 4px 12px;
}
.rr-game .rr-card {
  position: relative;
  width: min(14.5cqw, 112px);
  min-width: 0;
  border-radius: 12% / 8.45%;
  transition: transform .15s, box-shadow .15s;
}
.rr-card:enabled { touch-action: none; cursor: grab; box-shadow: 0 0 0 3px #62ecd2; }
.rr-card.rr-blocked .rr-face { filter: saturate(.8) brightness(.96); }
@media (hover: hover) {
  .rr-card:enabled:hover { transform: translateY(-5px); }
}
.rr-game .rr-card[aria-pressed='true'] {
  transform: translateY(-6px);
  box-shadow: 0 0 0 2px #101c29, 0 0 0 5px #ffe391, 0 8px 25px #efc87f35;
}
.rr-game .rr-card.rr-dragging { opacity: .3; cursor: grabbing; }
.rr-ghost {
  position: absolute;
  z-index: 9;
  transform: translate(-50%, -58%) rotate(5deg);
  box-shadow: 0 0 0 2px #fff, 0 12px 30px #0006;
  opacity: .96;
}
.rr-game .rr-valid, .rr-duet { position: absolute; top: -9px; pointer-events: none; }
.rr-duet { left: 50%; transform: translateX(-50%); border-radius: 7px; padding: 1px 7px; }
.rr-game .rr-valid {
  right: -7px;
  color: #0b2530;
  width: 22px;
  height: 22px;
  background: #62ecd2;
  border: 2px solid #0c141d;
  padding: 1px;
  border-radius: 50%;
}
@container (min-width: 551px) {
  .rr-hand:has(> :nth-child(7)) .rr-card { width: min(10.65cqw, 102px); }
  .rr-hand:has(> :nth-child(9)) .rr-card { width: min(8.1cqw, 80px); }
}
@container (max-width: 690px) {
  .rr-heading { padding-bottom: 9px; }
  .rr-game .rr-tool, .rr-game .rr-primary { min-height: 44px; padding-inline: 12px; font-size: 13px; }
  .rr-game .rr-exit { width: 44px; }
  .rr-game .rr-card { width: 14.1cqw; }
  .rr-warning { padding-inline: 5px; font-size: 11px; }
  .rr-game .rr-valid { width: 18px; height: 18px; right: 50%; transform: translateX(50%); }
  .rr-duet { font-size: 11px; padding: 1px 5px; }
  .rr-details { gap: 4px; }
  .rr-name { font-size: 12px; }
}
@container (max-width: 760px) {
  .rr-seat:is([data-side='1'], [data-side='3']) .rr-details { flex-direction: column; gap: 2px; }
}
@container (max-width: 550px) {
  .rr-heading { gap: 7px; }
  .rr-board {
    --rr-side: clamp(44px, 16cqw, 78px);
    --rr-small: clamp(17px, 5.4cqw, 23px);
    --rr-space: clamp(5px, 1.9cqw, 10px);
    --rr-top: clamp(60px, 24.5cqw, 114px);
    border-radius: 18px;
    padding: 14px 9px;
  }
  .rr-board::after { border-radius: 13px; inset: 5px; }
  .rr-board .rr-seat:is([data-side='0'], [data-side='2']) {
    flex-direction: row;
    justify-content: center;
    gap: 10px;
    width: min(100%, 240px);
  }
  .rr-seat:is([data-side='0'], [data-side='2']) .rr-details { max-width: 51%; }
  .rr-seat:is([data-side='1'], [data-side='3']) .rr-name { max-width: 100%; font-size: 11px; }
  .rr-seat:is([data-side='1'], [data-side='3']) .rr-warning { max-width: 100%; font-size: 10px; padding: 2px 3px; line-height: 1.2; white-space: normal; }
  .rr-count { min-height: 19px; padding-inline: 4px; gap: 2px; font-size: 11px; }
  .rr-count .rr-icon { width: 11px; height: 11px; }
  .rr-table { width: min(100%, 260px); grid-template-columns: minmax(0, 1fr) var(--rr-top); gap: 12px; }
  .rr-stack { margin-bottom: 7px; }
  .rr-direction { grid-column: 1/-1; flex-direction: row; max-width: 100%; gap: 5px; }
  .rr-direction .rr-icon { width: 20px; }
  .rr-direction .rr-name { min-width: 0; font-size: 12px; }
  .rr-direction .rr-caption { flex: none; }
  .rr-status { flex-direction: column; gap: 2px; }
  .rr-wait-seats span { padding-inline: 4px; font-size: 11px; }
  .rr-controls { margin: 9px 0; }
  .rr-hand {
    --rr-width: clamp(46px, min(24cqw, 11svh), 95px);
    --rr-columns: 3;
    --rr-gap: 13px;
    margin-inline: auto;
    max-width: calc((var(--rr-width) + var(--rr-gap)) * var(--rr-columns) + 8px);
    gap: 16px var(--rr-gap);
  }
  .rr-hand:has(> :nth-child(7)) { --rr-columns: 4; --rr-width: max(46px, min(20cqw, 10svh)); }
  .rr-hand:has(> :nth-child(9)) { --rr-columns: 5; --rr-width: max(46px, min(16cqw, 7.5svh)); --rr-gap: 11px; }
  .rr-hand .rr-card { width: var(--rr-width); }
}
@container (max-width: 350px) {
  .rr-rules .rr-icon { display: none; }
  .rr-game .rr-tool, .rr-game .rr-primary { padding-inline: 8px; }
  .rr-controls { gap: 4px; }
  .rr-controls:has(.rr-primary) .rr-self span { display: none; }
  .rr-hand { --rr-width: max(46px, min(22cqw, 9svh)); }
  .rr-caption { font-size: 10px; }
  .rr-count .rr-icon { display: none; }
  .rr-wait-seats .rr-empty { white-space: normal; text-align: center; }
  .rr-duet { font-size: 10px; padding-inline: 4px; }
}
@media (max-height: 720px) {
  .rr-board { padding-block: 15px; }
  .rr-controls { margin-block: 8px; }
  .rr-hand { padding-bottom: 7px; }
  @container (min-width: 551px) {
    .rr-board { --rr-top: min(16.5svh, 125px); --rr-small: 26px; }
  }
  @container (max-width: 550px) {
    .rr-hand:has(> :nth-child(9)) { --rr-width: max(44px, min(16cqw, 6.9svh)); row-gap: 14px; }
  }
}
@media (max-height: 640px) {
  .rr-heading { padding-bottom: 6px; }
  .rr-board { padding-block: 10px; }
  .rr-hand { --rr-width: max(46px, min(22cqw, 8.3svh)); }
  .rr-controls { margin-block: 6px; }
  @container (max-width: 550px) {
    .rr-arena:has(.rr-card:nth-child(9)) .rr-board { --rr-top: 67px; --rr-small: 16px; padding-block: 10px; }
    .rr-arena:has(.rr-card:nth-child(9)) .rr-status { flex-direction: row; gap: 7px; }
    .rr-arena:has(.rr-card:nth-child(9)) .rr-status h2 { font-size: 14px; }
    .rr-arena:has(.rr-card:nth-child(9)) .rr-status p { font-size: 11px; }
    .rr-hand:has(> :nth-child(9)) { --rr-width: max(44px, min(16cqw, 7.5svh)); row-gap: 13px; }
  }
}
@media (max-height: 500px) {
  html > body[data-app-kind='renk']:not(.app-lobby-open) main { padding-block: 5px; }
  @container (min-width: 551px) {
    .rr-game .rr-tool, .rr-game .rr-primary { min-height: 36px; font-size: 12px; padding-inline: 8px; }
    .rr-board {
      --rr-top: clamp(52px, 17cqh, 85px);
      --rr-small: clamp(13px, 4cqh, 20px);
      --rr-space: 5px;
      padding-block: 7px;
      border-radius: 18px;
    }
    .rr-board::after { inset: 4px; border-radius: 14px; }
    .rr-seat { gap: 2px; }
    .rr-board .rr-seat:is([data-side='0'], [data-side='2']) {
      flex-direction: row; justify-content: center; gap: 8px;
    }
    .rr-board .rr-seat .rr-details { flex-direction: row; gap: 4px; }
    .rr-details .rr-name { min-width: 0; }
    .rr-details, .rr-count { gap: 3px; font-size: 11px; }
    .rr-details .rr-warning { font-size: 10px; }
    .rr-stack { margin-bottom: 6px; }
    .rr-count { min-height: 17px; padding-inline: 4px; }
    .rr-direction .rr-icon { width: 36px; }
    .rr-caption, .rr-direction .rr-name { font-size: 11px; }
    .rr-status { gap: 8px; }
    .rr-status h2 { font-size: 15px; }
    .rr-status p { font-size: 11px; }
    .rr-controls { min-height: 36px; gap: 6px; margin: 4px 0; }
    .rr-controls .rr-primary { min-width: 58px; }
    .rr-self strong, .rr-self > span, .rr-controls > span { font-size: 11px; }
    .rr-controls:has(.rr-primary) .rr-self > span { display: none; }
    .rr-hand { gap: 15px 11px; --rr-width: clamp(46px, min(10.5cqw, 16cqh), 78px); }
    .rr-game .rr-hand .rr-card { width: var(--rr-width); }
    .rr-game .rr-board.rr-waiting { min-height: 0; row-gap: 0; padding-block: 9px; }
    .rr-sample .rr-face { width: 50px; }
    .rr-duet { font-size: 10px; padding-inline: 4px; }
    .rr-game .rr-valid { width: 17px; height: 17px; right: 50%; transform: translateX(50%); }
  }
}
@container (min-width: 551px) {
  .rr-hand:has(> :nth-child(11)) {
    --rr-gap: clamp(7px, 1.25cqw, 12px);
    column-gap: var(--rr-gap);
  }
  .rr-game .rr-hand:has(> :nth-child(11)) .rr-card {
    width: clamp(44px, (100cqw - 10px - 11 * var(--rr-gap)) / 12, min(72px, 16cqh));
  }
}
@container (max-width: 550px) {
  .rr-hand:has(> :nth-child(11)) {
    --rr-columns: 6;
    --rr-gap: clamp(6px, 2.5cqw, 12px);
    --rr-width: clamp(41px, (100cqw - 10px - 5 * var(--rr-gap)) / 6, min(74px, 8.5cqh));
  }
}
@media (prefers-reduced-motion: reduce) {
  .rr-game button { transition: none; }
}
`,Aa={"chess-1":[Qe,""],"okey-1":[Oe,Pe],"okey101-1":[Oe,Pe],"tavla-1":[la,za],"renk-1":[ba,qa]};function Ma(n){const a=ie.useRef(null),t=ie.useRef(n);t.current=n;const r=ie.useRef(null),{table:p,userId:y,view:{roomId:g,role:c,snapshot:l}}=n;return ie.useLayoutEffect(()=>{const o=a.current,f=o.shadowRoot??o.attachShadow({mode:"open"}),[M,w]=Aa[p],q=document.createElement("style"),H=p.slice(0,-2);q.textContent=[va,w,wa].join(`
`).replaceAll(":root",":host").replace(/\bbody\b/g,".jg-surface")+`
`+ya;const m=document.createElement("div");m.className="jg-surface",m.dataset.appKind=H;const i=document.createElement("main");i.id="app",m.append(i),f.replaceChildren(q,m);let h=!0,z=!1,S=null,V;const k=()=>{if(!h)return;const O=t.current.view.snapshot;if(!(!O?.publicState||t.current.view.roomId!==g)){V?.();try{V=A.render(O.publicState,{roomId:g,role:c,privateState:c==="player"?O.privateState:null,rackLayout:c==="player"?t.current.rackLayout:void 0,participants:O.participants,retryCommand:S,onRetry:d})}catch{t.current.onError(_e.t("socialRoom.gameRenderFailed"))}}},U=async(O,s,E=crypto.randomUUID())=>{if(!h||z||c!=="player"||t.current.view.roomId!==g)throw Error("DISPOSED");z=!0,S=null;try{await t.current.onCommand(O,s,E)}catch(G){const $=G;throw h&&["TIMEOUT","SERVICE_UNAVAILABLE"].includes($.code||$.message||"")&&(S={name:O,data:s,requestId:E}),G}finally{z=!1,S&&k()}},d=()=>{S&&!z&&U(S.name,S.data,S.requestId).then(k,()=>{S||k()})},A=M({root:i,kind:H,onRedraw:k,onRetry:d,onCommand:U,user:()=>({id:y,displayName:t.current.name(y)}),displayName:(O,s)=>be(s?.find(E=>E.id===O),t.current.name(O)),clock:()=>Date.now()+(t.current.view.clockOffset||0),onLeave:()=>{h&&t.current.onLeave()},attempt:async O=>{try{await O()}catch{}}});return r.current=k,()=>{h=!1,r.current=null,V?.(),A.dispose?.(),f.replaceChildren()}},[p,y,c,g]),ie.useLayoutEffect(()=>r.current?.(),[l,p,y,c,g]),Fe.jsx("div",{ref:a,className:"jg-embedded","data-board":p})}export{Ma as default};
