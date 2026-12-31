(() => {
  const root = document.documentElement, $ = (s, e = document) => e.querySelector(s), $$ = (s, e = document) => [...e.querySelectorAll(s)];
  const calm = matchMedia('(prefers-reduced-motion: reduce)'), phone = matchMedia('(max-width: 640px)'), flat = matchMedia('(max-width: 1020px)');
  const light = () => root.dataset.theme === 'light';
  const keep = (k, v) => { try { localStorage.setItem(k, v) } catch {} };

  // ---- 语言、深浅色 ----
  $$('[data-lang]').forEach(a => ['click', 'auxclick'].forEach(e => a.addEventListener(e, () => { keep('lang', a.dataset.lang); a.href = a.href.split('#')[0] + location.hash })));
  const paintTheme = () => {
    $('meta[name=theme-color]').content = light() ? '#ffffff' : '#050505';
    clips.forEach(c => c.dress());
    $$('.looks img').forEach(i => { i.src = i.dataset.src.replace('THEME', root.dataset.theme) });
    scenes.forEach(s => s.draw());
  };
  $('#theme').addEventListener('click', () => { root.dataset.theme = light() ? 'dark' : 'light'; keep('theme', root.dataset.theme); paintTheme() });
  matchMedia('(prefers-color-scheme: light)').addEventListener('change', e => {
    let own; try { own = localStorage.getItem('theme') } catch {}
    if (!own) { root.dataset.theme = e.matches ? 'light' : 'dark'; paintTheme() }
  });

  // ---- 真的界面：图换成录像，放完停在最后一帧 ----
  class Clip {
    constructor(el, small) {
      this.el = el; this.small = small; this.img = $('img', el); this.wanted = false;
      this.video = $('video', el);
      this.video.addEventListener('playing', () => el.classList.add('on'));
      this.video.addEventListener('ended', () => el.classList.add('ended'));
      $('.again', el).addEventListener('click', () => this.play(true));
      this.dress();
    }
    name() { return this.el.dataset.base + (this.small() ? 'narrow' : 'wide') + '-' + root.dataset.theme }
    dress() {
      const n = this.name();
      if (n === this.now) return;
      this.now = n;
      $$('source', this.el).forEach(s => s.remove());
      this.img.src = n + '.webp';
      this.el.classList.remove('on', 'ended');
      this.video.removeAttribute('src');
      if (this.wanted) this.play(true);
    }
    play(again) {
      this.wanted = true;
      if (calm.matches && !again) return this.el.classList.add('ended');
      if (!this.video.getAttribute('src')) this.video.src = this.now + '.mp4';
      if (again) this.video.currentTime = 0;
      this.el.classList.remove('ended');
      this.video.play().catch(() => this.el.classList.add('ended'));
    }
    stop() { this.wanted = false; this.video.pause() }
  }
  const clips = [];
  const hero = new Clip($('.hero .clip'), () => phone.matches);
  clips.push(hero);

  // 宽屏：左边说到哪句，右边就放哪段。窄屏：每句下面各放各的
  const steps = $$('.lines li'), screen = $('.screen');
  steps.forEach(li => {
    const inline = $('.clip', li);
    li.small = new Clip(inline, () => true);
    const big = inline.cloneNode(true);
    big.className = 'clip';
    screen.append(big);
    li.big = new Clip(big, () => false);
    clips.push(li.small, li.big);
  });
  let on = null;
  const step = li => {
    if (li === on) return;
    on = li;
    steps.forEach(s => {
      s.classList.toggle('on', s === li);
      s.big.el.classList.toggle('now', s === li);
      if (s !== li) s.big.stop();
    });
    if (started) li.big.play(li.big.video.currentTime > 0);
  };
  let started = false;
  const pick = () => {
    if (flat.matches) return;
    const mid = innerHeight / 2;
    let best = steps[0], d = 1e9;
    for (const s of steps) { const r = s.getBoundingClientRect(), k = Math.abs((r.top + r.bottom) / 2 - mid); if (k < d) { d = k; best = s } }
    step(best);
  };
  new IntersectionObserver(([e]) => {
    started = e.isIntersecting;
    if (flat.matches || !on) return;
    started ? on.big.play() : on.big.stop();
  }, { threshold: .35 }).observe(screen);
  const watch = new IntersectionObserver(es => es.forEach(e => {
    const c = e.target.clip;
    e.isIntersecting ? c.video.ended || c.play() : c.stop();
  }), { threshold: .55 });
  [hero, ...steps.map(s => s.small)].forEach(c => { c.el.clip = c });
  steps.forEach(s => watch.observe(s.small.el));
  [phone, flat].forEach(m => m.addEventListener('change', () => { clips.forEach(c => c.dress()); pick() }));
  setTimeout(() => watch.observe(hero.el), calm.matches ? 0 : 900);

  // ---- 问多少 ----
  const level = v => {
    $$('.levels dd').forEach(d => { const [k, ...t] = d.getAttribute('data-' + v).split(':'); d.className = k; d.textContent = t.join(':') });
    const n = $('.levels .note'); n.textContent = n.getAttribute('data-' + v);
  };
  $$('[name=level]').forEach(r => r.addEventListener('change', () => level(r.value)));
  level($('[name=level]:checked').value);

  // ---- 五种背景 ----
  const looks = $$('.looks button');
  const show = b => looks.forEach(x => x.setAttribute('aria-pressed', x === b));
  looks.forEach(b => { b.addEventListener('click', () => show(b)); b.addEventListener('pointerenter', e => e.pointerType === 'mouse' && show(b)) });

  // ---- 复制 ----
  const copy = $('#copy'), said = copy.textContent;
  copy.addEventListener('click', async () => {
    const p = $('#prompt');
    try { await navigator.clipboard.writeText(p.textContent) } catch { getSelection().selectAllChildren(p); document.execCommand('copy') }
    copy.textContent = copy.dataset.done; setTimeout(() => copy.textContent = said, 1800);
  });

  // ---- 在手机上看：装要在电脑上装 ----
  const send = $('#send');
  if (/Android|iPhone|iPad/.test(navigator.userAgent)) {
    send.hidden = false;
    send.addEventListener('click', async () => {
      const url = location.href.split(/[?#]/)[0];
      if (navigator.share) return navigator.share({ title: document.title, url }).catch(() => {});
      try { await navigator.clipboard.writeText(url); send.textContent = send.dataset.done } catch {}
    });
  }

  // ---- 沙丘：照 SynexUI 自带的「远山」写的，换成砖红和黑。只在滚动、改大小时才画 ----
  const FRAG = `precision highp float;uniform vec2 R;uniform float rise,scroll,light,front,H,K,sy,foot;
float h(vec2 p){vec3 q=fract(vec3(p.xyx)*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){float a=.5,s=0.;for(int i=0;i<4;i++){s+=a*n(p);p=mat2(.825,.565,-.565,.825)*p*2.03+7.1;a*=.5;}return s;}
void main(){
 vec2 p=vec2(gl_FragCoord.x,R.y-gl_FragCoord.y)/K;float W=R.x/K,x0=p.x-W*.5;
 vec2 s=vec2(0.,sy+(1.-rise)*.24-scroll*.05);float d=length(vec2(x0,p.y-s.y));
 vec3 bg=mix(vec3(.0196),vec3(1.),light);
 vec3 glowc=mix(vec3(.62,.215,.115),vec3(.93,.60,.46),light);
 float up=max(H-p.y,0.);
 float g=exp(-up*2.6)*exp(-abs(x0)*.85)*rise;
 vec3 c=mix(bg,glowc,g*mix(.95,.62,light));
 c+=mix(vec3(.55,.20,.10),vec3(.05,.02,.0),light)*exp(-max(d-.2,0.)*5.5)*.55*rise;
 float disc=1.-smoothstep(.2,.2+2.2/K,d);
 vec3 sun=mix(mix(vec3(1.,.72,.54),vec3(.80,.30,.17),smoothstep(-.2,.16,p.y-s.y)),mix(vec3(1.,.90,.82),vec3(.95,.66,.51),smoothstep(-.2,.16,p.y-s.y)),light);
 c=mix(c,sun,disc);
 float a=front>.5?0.:1.;
 for(int i=0;i<6;i++){
  float k=float(i);if(front>.5&&k<4.5)continue;if(front<.5&&k>4.5)continue;
  float x=x0*(.75+k*.24)+k*13.7+4.;
  float ridge=H+k*.082+scroll*.05*(3.-k)-.19*(fbm(vec2(x*1.15,k*5.))-.42)-.010*n(vec2(x*9.,k));
  if(front>.5)ridge=foot-.035-scroll*.05-.17*(fbm(vec2(x*1.15,k*5.))-.42)-.010*n(vec2(x*9.,k))+.07*exp(-x0*x0*3.);
  float m=smoothstep(ridge-1./K,ridge+1.2/K,p.y);
  float dp=(k+1.)/6.;float in_=p.y-ridge;
  vec3 far=mix(vec3(.42,.150,.085),vec3(.94,.70,.58),light);
  vec3 near=mix(vec3(.0196),vec3(1.),light);
  vec3 col=mix(far*mix(rise,1.,light),near,pow(dp,mix(.62,.8,light)));
  float lit=exp(-abs(x0)*1.5)*rise;
  col+=mix(vec3(.95,.42,.25),vec3(1.),light)*exp(-in_*mix(46.,30.,light))*lit*mix(.34,.5,light)*(1.-dp*.72);
  col=mix(col,near,smoothstep(0.,.30,in_));
  c=mix(c,col,m);a=max(a,m);
 }
 c+=(h(gl_FragCoord.xy)-.5)/170.;
 gl_FragColor=vec4(c*a,a);}`;
  class Scene {
    constructor(cv, front, place) {
      this.cv = cv; this.front = front; this.place = place; this.rise = calm.matches ? 1 : 0;
      const gl = this.gl = cv.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, powerPreference: 'low-power' });
      if (!gl) return cv.remove();
      const p = gl.createProgram(), add = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); gl.attachShader(p, o) };
      add(gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}'); add(gl.FRAGMENT_SHADER, FRAG); gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) { console.warn(gl.getProgramInfoLog(p)); this.gl = null; return cv.remove() }
      gl.useProgram(p); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0); gl.bindAttribLocation(p, 0, 'a'); gl.vertexAttribPointer(gl.getAttribLocation(p, 'a'), 2, gl.FLOAT, false, 0, 0);
      this.u = new Proxy({}, { get: (o, k) => o[k] ??= gl.getUniformLocation(p, k) });
    }
    draw() {
      const { gl, cv, u } = this;
      if (!gl) return;
      const r = cv.getBoundingClientRect();
      if (!r.width || r.bottom < -80 || r.top > innerHeight + 80) return;
      const q = Math.min(devicePixelRatio || 1, 1.5), w = Math.round(r.width * q), h = Math.round(r.height * q);
      if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h }
      gl.viewport(0, 0, w, h);
      const at = this.place(r);
      gl.uniform2f(u.R, w, h); gl.uniform1f(u.K, at.unit * q); gl.uniform1f(u.H, at.horizon / at.unit); gl.uniform1f(u.sy, at.sun / at.unit); gl.uniform1f(u.foot, (at.foot || 0) / at.unit);
      gl.uniform1f(u.rise, this.rise); gl.uniform1f(u.scroll, at.scroll); gl.uniform1f(u.light, light() ? 1 : 0); gl.uniform1f(u.front, this.front);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
  }
  const win = $('.hero .window'), get = $('.get');
  const inHero = r => { const top = win.offsetTop, unit = Math.min(Math.max(r.width * .62, 560), 1000); return { unit, horizon: top + win.offsetHeight * .5, foot: top + win.offsetHeight, sun: top + unit * .2 - Math.min(58, r.width * .06), scroll: calm.matches ? 0 : Math.min(scrollY / innerHeight, 1.6) } };
  const inGet = r => { const unit = Math.min(Math.max(r.width * .62, 520), 1000), horizon = $('.get h2').offsetTop - unit * .10; return { unit, horizon, sun: horizon - unit * .035, scroll: calm.matches ? 0 : Math.max(0, Math.min((innerHeight - r.top) / innerHeight, 1.4)) - .7 } };
  const scenes = [new Scene($('.hero .back'), 0, inHero), new Scene($('.hero .front'), 1, inHero), new Scene($('.get .dusk'), 0, inGet)];
  let due = false;
  const ask = () => { if (!due) { due = true; requestAnimationFrame(() => { due = false; scenes.forEach(s => s.draw()); pick() }) } };
  addEventListener('scroll', ask, { passive: true });
  new ResizeObserver(ask).observe(document.body);
  scenes[2].rise = 1;
  if (!calm.matches) {
    const t0 = performance.now(), up = now => {
      const t = Math.min((now - t0) / 2200, 1), e = 1 - Math.pow(1 - t, 3);
      scenes[0].rise = scenes[1].rise = e; scenes[0].draw(); scenes[1].draw();
      if (t < 1) requestAnimationFrame(up);
    };
    requestAnimationFrame(up);
    win.animate([{ transform: 'translateY(90px)', opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 1500, easing: 'cubic-bezier(.22,1,.36,1)', delay: 150, fill: 'backwards' });
    $$('.say > *').forEach((e, i) => e.animate([{ transform: 'translateY(22px)', opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 900, delay: 60 + i * 90, easing: 'cubic-bezier(.22,1,.36,1)', fill: 'backwards' }));
  }

  // ---- 顶上那条的玻璃边缘会把后面的东西折弯。只有 Chromium 认，别的浏览器就是普通的磨砂 ----
  const bar = $('.glass');
  const bend = () => {
    if (!navigator.userAgentData || !CSS.supports('backdrop-filter', 'url(#a)')) return;
    const w = bar.offsetWidth, h = bar.offsetHeight, r = h / 2, edge = 20, cv = document.createElement('canvas');
    cv.width = w; cv.height = h;
    const c = cv.getContext('2d'), im = c.createImageData(w, h);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const cx = Math.min(Math.max(x + .5, r), w - r), dx = x + .5 - cx, dy = y + .5 - r, l = Math.hypot(dx, dy) || 1, k = Math.max(0, 1 - (r - l) / edge), b = k * k, i = (y * w + x) * 4;
      im.data[i] = 128 - dx / l * b * 127; im.data[i + 1] = 128 - dy / l * b * 127; im.data[i + 2] = 128; im.data[i + 3] = 255;
    }
    c.putImageData(im, 0, 0);
    let s = $('#bend'); if (!s) { s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.id = 'bend'; s.setAttribute('width', 0); s.setAttribute('height', 0); s.style.position = 'absolute'; document.body.append(s) }
    s.innerHTML = `<filter id="lens" x="0" y="0" width="${w}" height="${h}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"><feGaussianBlur in="SourceGraphic" stdDeviation="5" result="soft"/><feImage href="${cv.toDataURL()}" x="0" y="0" width="${w}" height="${h}" result="map"/><feDisplacementMap in="soft" in2="map" scale="46" xChannelSelector="R" yChannelSelector="G" result="bent"/><feColorMatrix in="bent" type="saturate" values="1.5"/></filter>`;
    bar.style.backdropFilter = 'url(#lens)';
  };
  bend(); new ResizeObserver(bend).observe(bar);

  pick();
  if (light()) paintTheme();
})();
