import { snapSpring, spring, stepSpring } from './springs.mjs'

/**
 * The Manaburn living halftone field: one WebGL2 full-screen pass,
 * ordered-dithered through an 8×8 Bayer matrix, with distinct
 * physical behaviors that share one archival print family resemblance:
 *   0. organic  — original Studio drifting metaballs, lens swell & circular ripples
 *   1. currents — curl-noise ink streamlines, velocity-driven wake swirl & vortex eddies
 *   2. caustics — Voronoi ridge optical caustics, gravitational tethers & shock fission
 *   3. bloom   — layered petals and unfurling ink
 *   4. cinders  — updrafts of ash, crosswind & ballistic sparks
 *
 * Palette (paper or slate) and behavior are independent: any change sweeps a
 * dithered seam from the control that triggered it and can be interrupted mid-sweep.
 * Resting energy stays calm and subtle, ramping up on pointer interaction, pokes,
 * or dial adjustment. The focal text box stays calm. Reduced motion freezes time on
 * a composed frame for whichever behavior is chosen and drops pointer/ripple/seam
 * motion. Without WebGL2 the CSS halftone shows through.
 */

export const FIELD_FORMS = Object.freeze(['organic', 'currents', 'caustics', 'bloom', 'cinders'])
export const FIELD_TEXTURES = Object.freeze(['halftone', 'still', 'dots', 'hatch', 'off'])

export const FIELD_BEHAVIORS = Object.freeze({
  organic: Object.freeze({
    id: 'organic',
    index: 0,
    label: 'Organic',
    motion: 'Drifting metaballs',
    pointer: 'Radial density lens swell',
    poke: 'Expanding circular ink ripple',
    summary: 'Original Studio field: drifting ink pools that swell under the pointer and ripple on poke.',
  }),
  currents: Object.freeze({
    id: 'currents',
    index: 1,
    label: 'Currents',
    motion: 'Curl-noise calligraphic streamlines',
    pointer: 'Velocity wake and tangential swirl',
    poke: 'Spinning vortex eddy shedding sparks',
    summary: 'Directional ink currents that part and swirl with pointer velocity and spin spiral eddies on poke.',
  }),
  caustics: Object.freeze({
    id: 'caustics',
    index: 2,
    label: 'Caustics',
    motion: 'Voronoi optical ridge network',
    pointer: 'Refractive convergence and filament pull',
    poke: 'Faceted shock-front scatter and re-heal',
    summary: 'Luminous optical caustic ridges that gather toward the pointer and fracture then re-coalesce on poke.',
  }),
  bloom: Object.freeze({
    id: 'bloom',
    index: 3,
    label: 'Bloom',
    motion: 'Interleaved petals unfurl',
    pointer: 'Petals turn toward the pointer',
    poke: 'A new flower opens at the tap',
    summary: 'Petals open in overlapping layers. Bend them toward the pointer or tap to plant a flower.',
  }),
  cinders: Object.freeze({
    id: 'cinders',
    index: 4,
    label: 'Cinders',
    motion: 'Sparks rise through layers of ash',
    pointer: 'A crosswind bends the trails',
    poke: 'A spray of sparks rises and falls',
    summary: 'Sparks leave fine trails of ash. Brush them aside or tap to throw a fresh spray into the air.',
  }),
})

export const fieldName = name => name === 'orbits' ? 'bloom' : name
const FORM_INDEX = Object.fromEntries(FIELD_FORMS.map((name, index) => [name, index]))
const formIndexOf = (name) => {
  if (!Object.hasOwn(FORM_INDEX, name)) throw new RangeError('Unknown field form: ' + name)
  return FORM_INDEX[name]
}

const VS = `#version 300 es
in vec2 a;void main(){gl_Position=vec4(a,0.,1.);}`

// Each form returns ink and accent coverage for the same 8×8 ordered screen.
const FS = `#version 300 es
precision highp float;precision highp int;
out vec4 o;
uniform vec2 uRes;uniform float uT,uAsp,uPres,uE,uSub,uDot,uCount,uBal,uLensR,uRipS,uRipR;uniform vec2 uPtr,uVel,uBase;
uniform vec4 uW0,uW1,uCalm;uniform vec2 uWT0,uWT1;uniform vec4 uRip[4];
uniform vec3 BG0,BG1,INK0,INK1,AS0,AS1,AA0,AA1;
float h21(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
vec2 h22(vec2 p){float n=h21(p);return vec2(n,h21(p+n+19.17));}
uniform sampler2D uN;
float vn(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return texture(uN,(i+f+.5)/256.).r;}
float fbm3(vec2 p){float s=.5*vn(p);p=p*2.03+vec2(17.1,9.2);s+=.25*vn(p);p=p*2.03+vec2(17.1,9.2);return s+.125*vn(p);}
float fbm2(vec2 p){return .5*vn(p)+.25*vn(p*2.03+vec2(17.1,9.2));}
float bayer8(ivec2 p){int x=p.x&7,y=p.y&7,r=x^y;
 int v=((r&1)<<5)|((y&1)<<4)|((r&2)<<2)|((y&2)<<1)|((r&4)>>1)|((y&4)>>2);return (float(v)+.5)/64.;}
float rip(vec2 p){float s=0.;for(int i=0;i<4;i++){vec4 R=uRip[i];if(R.w<=0.)continue;
 float d=length(p-R.xy);float rad=R.z*.5*uRipR;float w=(.012+R.z*.03)*uRipR;
 s+=uRipS*R.w*exp(-pow((d-rad)/w,2.))*exp(-R.z*1.4);}return s;}

// 0: Organic — drifting metaballs + radial swell lens + circular ripple.
vec2 organic(vec2 p,float t,float rp){
 float f=0.;
 for(int i=0;i<10;i++){float fi=float(i);if(fi>=uCount)break;
  vec2 c=vec2(uAsp*(.10+.84*fract(fi*.618+.31))+.17*sin(t*(.13+.05*fi)+fi*2.1),.5+.38*cos(t*(.11+.04*fi)+fi*1.7));
  float r=.085+.05*fract(fi*.37+.2);vec2 d=p-c;f+=r*r/(dot(d,d)+1e-4);}
 vec2 dp=(p-uPtr)/uLensR;f+=uPres*(.010+.016*uE)/(dot(dp,dp)+.0025);
 float g=fbm2(p*4.2+vec2(t*.05,-t*.035));
 float v=clamp(smoothstep(.5,2.4,f)+(g-.41)*.5,0.,1.)+rp;
 float ac=smoothstep(3.4,7.5,f);
 return vec2(v,ac);}

// 1: Currents — curl-noise calligraphic ink streamlines, cursor velocity wake & vortex eddies.
vec2 currents(vec2 p,float t){
 vec2 q=p;
 // Pointer velocity wake: tangential swirl + directional drag around stylus
 vec2 dp=q-uPtr;float r2=dot(dp,dp)/(uLensR*uLensR);
 float w=min(1.8,uPres)*exp(-r2*16.);
 float spd=clamp(length(uVel),0.,2.5);
 vec2 tang=vec2(-dp.y,dp.x)/(length(dp)+.04);
 q-=w*(uVel*.11+tang*(.055+.07*spd));
 // Poke vortex eddies: counter-rotating spiral arms unwinding downstream
 float eddyAc=0.;
 for(int i=0;i<4;i++){vec4 R=uRip[i];if(R.w<=0.)continue;
  vec2 rd=q-R.xy;float d=length(rd);float age=R.z;
  float reach=(.16+age*.26)*uRipR;
  float env=uRipS*R.w*exp(-pow(d/max(.04,reach),2.))*exp(-age*1.15);
  float ang=atan(rd.y,rd.x);float spin=env*(2.6-age*.6);
  float cs=cos(spin),sn=sin(spin);
  q=R.xy+mat2(cs,-sn,sn,cs)*rd;
  float arm=pow(.5+.5*sin(3.*ang-d*30.+age*5.5),4.);
  eddyAc+=env*arm*1.35;}
 // Streamfunction + directional advection -> crisp woodcut flow filaments
 vec2 sc=q*1.55+vec2(t*.075,-t*.045);
 float e=.035;
 float psi=fbm3(sc);
 float psi2=fbm2(sc);
 float gx=(fbm2(sc+vec2(e,0.))-psi2)/e;
 float gy=(fbm2(sc+vec2(0.,e))-psi2)/e;
 vec2 curl=vec2(gy,-gx);
 float bands=5.+uCount*1.45;
 float phase=psi*bands+dot(q,vec2(.35,.22))*bands*.45-t*.55;
 float ridge=pow(.5+.5*sin(phase*6.28318),2.2);
 float fine=pow(.5+.5*sin((psi*bands*2.+t*.9)*6.28318),5.);
 float shear=clamp(length(curl)*1.6,0.,1.);
 float v=clamp(.06+.54*ridge*(.55+.45*shear)+.18*fine+w*.22,0.,1.);
 float wakeRim=w*smoothstep(.04,.16,length(dp)/uLensR)*(.55+.65*spd);
 float ac=clamp(smoothstep(.62,.95,ridge*shear)*.58+wakeRim*.85+eddyAc,0.,1.);
 return vec2(v,ac);}

// 2: Caustics — Voronoi ridge optical network, refractive focal pull & shock-front fission.
vec2 caustics(vec2 p,float t){
 vec2 q=p;
 // Pointer gravitational refraction: bends ridges inward toward cursor focus
 vec2 dp=q-uPtr;float pd=length(dp)/uLensR;
 float pull=min(1.5,uPres)*exp(-pd*pd*15.);
 q+=dp*pull*.34;
 // Poke faceted shock-front: fractures cells outward then lets them re-coalesce
 float shatter=0.;
 for(int i=0;i<4;i++){vec4 R=uRip[i];if(R.w<=0.)continue;
  vec2 rd=q-R.xy;float d=length(rd);float age=R.z;
  float front=age*.48*uRipR;
  float shell=exp(-pow((d-front)/((.05+age*.04)*uRipR),2.))*exp(-age*1.3);
  float push=uRipS*R.w*shell;
  q-=normalize(rd+vec2(1e-4))*push*.12;
  shatter+=push;}
 float scale=3.2+uCount*.55;
 vec2 st=q*scale;vec2 ib=floor(st);vec2 fb=fract(st);
 float d1=8.,d2=8.;
 for(int y=-1;y<=1;y++){
  for(int x=-1;x<=1;x++){
   vec2 nb=vec2(float(x),float(y));
   vec2 rnd=h22(ib+nb);
   vec2 pt=nb+.5+.36*sin(t*(.55+rnd*.45)+6.28318*rnd);
   float d=length(pt-fb);
   if(d<d1){d2=d1;d1=d;}
   else if(d<d2){d2=d;}
  }
 }
 float edge=d2-d1;
 float filament=1.-smoothstep(.02,.18,edge);
 float node=(1.-smoothstep(.0,.12,edge))*smoothstep(.26,.48,d1);
 float pool=smoothstep(.25,.75,d1)*.24;
 float v=clamp(pool+filament*.78+pull*.28+shatter*.45,0.,1.);
 float glint=pow(filament,2.8)*(.55+node*.65)+pull*exp(-pd*pd*38.)*.85+shatter*(.45+.95*filament);
 float ac=clamp(glint*.72,0.,1.);
 return vec2(v,ac);}

// Nested whorls with staggered tips and fine folds down each petal.
vec2 flower(vec2 q,float phase){
 float r=length(q),a=atan(q.y,q.x+.00001);
 vec2 ink=vec2(0.);
 for(int i=0;i<4;i++){
  float j=float(i);
  float v=(a+.44*j+.08*sin(phase+j)+.61*r)*(6.+floor(uCount)-j);
  float fold=.5+.5*cos(v);
  float edge=(1.-.215*j)*(.61+.37*sqrt(fold))*(.93+.07*sin(phase-j));
  float inside=1.-smoothstep(edge-.025,edge,r);
  float grain=.5+.5*cos(5.*v+6.*r);
  float line=1.-smoothstep(.0,.07,abs(edge-r));
  ink=mix(ink,vec2(.02+.57*(1.-fold)+.25*grain+.62*line,.05*fold+.28*j*line),inside);}
 return mix(ink,vec2(.2,.95),1.-smoothstep(.09,.14,r));}
vec2 bloom(vec2 p,float t){
 vec2 d=p-uPtr;
 p+=d*min(1.,uPres)*exp(-10.*dot(d,d)/(uLensR*uLensR))*.6;
 vec2 ink=flower((p-vec2(.5*uAsp,.5))*2.04,t*.87);
 for(int i=0;i<4;i++){vec4 R=uRip[i];if(R.w<=0.)continue;
  float size=.02+.36*smoothstep(0.,1.5,R.z)*uRipR;
  ink+=uRipS*flower((p-R.xy)/size,t)*(1.-smoothstep(.75,1.85,R.z));}
 return ink;}

// 5: Cinders. Stagger height and updraft speed by column. Each head and taper
// fit inside one cell, so each layer needs just one spark sample per point.
vec2 ash(vec2 p,float t,float scale){
 vec2 q=vec2(p.x-.17*p.y+.028*sin(p.y*6.-t*.53),p.y)*scale;
 vec2 column=h22(vec2(floor(q.x),scale));
 q.y+=column.x-t*(.32+.34*column.y);
 vec2 seed=h22(floor(q)+scale);
 vec2 d=fract(q)-vec2(.22+.56*seed.x,.6+.21*seed.y);
 d.x+=d.y*(.34-seed.x*.65)*d.y;
 float heat=smoothstep(.04,.72,seed.y);
 float taper=smoothstep(-.56,0.,d.y)*(1.-smoothstep(0.,.08,d.y));
 float trail=taper*(1.-smoothstep(.008,.065+.06*taper,abs(d.x)));
 float head=1.-smoothstep(.02,.13,length(d));
 return (.28+.72*heat)*vec2(trail,head+.36*trail);}
vec2 cinders(vec2 p,float t){
 vec2 dp=(p-uPtr)/uLensR;
 float wind=min(uPres,1.6)*exp(-dot(dp,dp)*18.);
 vec2 q=p-wind*vec2(.12+.13*uVel.x,.045+.06*uVel.y);
 float scale=1.65+.34*uCount;
 vec2 ink=ash(q,t,scale)+.68*ash(q+vec2(2.,0.),t*.81,scale*1.79);
 for(int i=0;i<4;i++){vec4 R=uRip[i];if(R.w<=0.)continue;
  vec2 d=(p-R.xy)/uRipR;
  float age=R.z;
  for(int k=-2;k<=2;k++){
   float j=float(k);
   vec2 v=vec2(j*.135,.69-.077*j*j+.1*sin(j*4.));
   float spark=length(d-age*(v-vec2(0.,.39*age)));
   ink.y+=uRipS*(1.-smoothstep(.009,.047,spark))*(1.-smoothstep(.4,1.7,age));}}
 return min(ink,vec2(1.));}

vec2 evalForm(int id,vec2 p,float t,float rp,out float isSec){
 isSec=id==2?1.:0.;
 if(id==0)return organic(p,t,rp);
 if(id==1)return currents(p,t);
 if(id==2)return caustics(p,t);
 if(id==3)return bloom(p,t);
 return cinders(p,t);}

void main(){
 vec2 cell=floor(gl_FragCoord.xy/uSub);vec2 loc=fract(gl_FragCoord.xy/uSub)-.5;
 vec2 fc=cell+.5;vec2 p=fc/(uRes.y/uSub);float t=uT;
 float pal=uBase.y;float d0=length(p-uW0.xy),d1=length(p-uW1.xy);
 float rp=rip(p);
 int fBase=int(uBase.x+.5);
 float m=0.;
 vec2 res=evalForm(fBase,p,t,rp,m);
 if(uW0.z>0.){
  float k=clamp((uW0.z-d0)/.14,0.,1.);
  pal=mix(pal,uWT0.y,k);
  int f0=int(uWT0.x+.5);
  if(k>.001&&f0!=fBase){float m0=0.;vec2 r0=evalForm(f0,p,t,rp,m0);res=mix(res,r0,k);m=mix(m,m0,k);}
 }
 if(uW1.z>0.){
  float k=clamp((uW1.z-d1)/.14,0.,1.);
  pal=mix(pal,uWT1.y,k);
  int f1=int(uWT1.x+.5);
  if(k>.001){float m1=0.;vec2 r1=evalForm(f1,p,t,rp,m1);res=mix(res,r1,k);m=mix(m,m1,k);}
 }
 float wake=clamp(uE*.65+min(1.,uPres)*.35,0.,1.);
 float v=res.x*(.84+.24*wake),ac=res.y*(.78+.38*wake)*(1.+uBal);
 float fth=min(.09,uAsp*.085);
 vec2 lo=smoothstep(uCalm.xy-fth,uCalm.xy+.01,p),hi=1.-smoothstep(uCalm.zw-.01,uCalm.zw+fth,p);
 float calm=lo.x*lo.y*hi.x*hi.y;v*=1.-calm;ac*=1.-calm;
 float seam=0.;
 if(uW0.z>0.)seam=max(seam,exp(-pow((uW0.z-d0)/.011,2.)));
 if(uW1.z>0.)seam=max(seam,exp(-pow((uW1.z-d1)/.011,2.)));
 float th=bayer8(ivec2(cell));
 vec3 bg=mix(BG0,BG1,pal);vec3 col=bg;
 if(v>th)col=mix(INK0,INK1,pal);
 if(ac>fract(th+.37))col=mix(mix(AS0,AS1,pal),mix(AA0,AA1,pal),m);
 bool seamHit=seam*.95>th;
 if(uSub>1.&&!seamHit&&length(loc)>uDot*.5)col=bg;
 if(seamHit)col=mix(mix(AS0,AS1,1.-pal),mix(AA0,AA1,1.-pal),m);
 o=vec4(col,seamHit?1.:pal*.5);}`

// Fast blit pass: expands 1-pixel-per-cell field texture into crisp round dots
// without re-evaluating noise/metaball/Voronoi math for every subpixel.
const BLIT_FS = `#version 300 es
precision highp float;precision highp int;
out vec4 o;
uniform sampler2D uCell;
uniform float uSub,uDot;
uniform vec3 BG0,BG1;
void main(){
 ivec2 cell=ivec2(floor(gl_FragCoord.xy/uSub));
 vec2 loc=fract(gl_FragCoord.xy/uSub)-.5;
 vec4 c=texelFetch(uCell,cell,0);
 if(c.a<.75&&length(loc)>uDot*.5)o=vec4(mix(BG0,BG1,min(1.,c.a*2.)),1.);
 else o=vec4(c.rgb,1.);
}`

const UNIFORMS = [
  'uRes', 'uT', 'uAsp', 'uBase', 'uPres', 'uE', 'uPtr', 'uVel', 'uW0', 'uW1', 'uWT0', 'uWT1',
  'uCalm', 'uRip', 'uN', 'uSub', 'uDot', 'uCount', 'uBal', 'uLensR', 'uRipS', 'uRipR',
  'BG0', 'BG1', 'INK0', 'INK1', 'AS0', 'AS1', 'AA0', 'AA1',
]

const WAVE_MS = 1050
// The source colors: paper and slate, their ink, vermilion dots on the primary
// fields and slate-blue on dark caustics (vermilion on paper).
const SOURCE = {
  canvas: ['#ECE7DB', '#0E1115'],
  ink: ['#1B1A16', '#8F99A6'],
  primary: ['#D23F1E', '#E85B3A'],
  secondary: ['#D23F1E', '#7EA2FF'],
}
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
const defaultFormForPalette = (pal) => (pal === 1 ? 2 : 0)
/** Tunable defaults with less-is-more restraint: smaller dots, calmer drift, subtle resting energy. */
export const FIELD_DEFAULTS = Object.freeze({
  cell: 3, dot: 0.7, count: 5, speed: 0.6, balance: 0, calm: 16, lens: 1, lensReach: 1, ripple: 1, rippleReach: 1,
})

/**
 * Mount the field on `canvas` inside the fixed `box`. `calmBox` returns the
 * element (or a list of elements) whose rectangle the field keeps clear; by
 * default every `[data-calm]` element. Hidden, inert and zero-area elements are
 * ignored, and several visible ones clear their union.
 */
export function mountField(
  box,
  canvas,
  theme,
  calmBox = () => document.querySelectorAll('[data-calm]'),
) {
  const motion = window.matchMedia('(prefers-reduced-motion: reduce)')
  let reduce = motion.matches
  const initialPal = theme === 'dark' ? 1 : 0
  const st = {
    // form indexes FIELD_FORMS in its public order.
    // pal: 0 paper, 1 slate. The form follows the palette (light->organic, dark->caustics) until setForm().
    form: defaultFormForPalette(initialPal),
    pal: initialPal,
    formFollows: true,
    time: 0,
    tune: { ...FIELD_DEFAULTS },
    colors: null,
    waves: [],
    rip: [],
    calm: [0, 0, 0, 0],
    calmT: [0, 0, 0, 0],
    px: spring(90, 17),
    py: spring(90, 17),
    vx: spring(55, 13),
    vy: spring(55, 13),
    pres: spring(40, 12),
    energy: 0,
    W: 0,
    H: 0,
    sub: 1,
    cssW: 0,
    cssH: 0,
    boost: 0,
  }
  function paint(colors = {}) {
    const accent = colors.accent
    st.colors = {
      canvas: (colors.canvas ?? SOURCE.canvas).map(rgb),
      ink: (colors.ink ?? SOURCE.ink).map(rgb),
      primary: (accent ?? colors.primary ?? SOURCE.primary).map(rgb),
      secondary: (accent ?? colors.secondary ?? SOURCE.secondary).map(rgb),
    }
  }
  paint()
  let raf = 0
  let last = 0
  let paused = false
  let alive = true

  const gl = canvas.getContext('webgl2', {
    antialias: false,
    alpha: false,
    depth: false,
    stencil: false,
    premultipliedAlpha: false,
    desynchronized: true,
  })
  const U = {}
  const BU = {}
  let fieldProg = null
  let blitProg = null
  let fbo = null
  let cellTex = null
  let cellW = 0
  let cellH = 0
  let ok = false
  let resources = []

  function initializeWebGL() {
    if (!gl) return false
    const shader = (type, src) => {
      const s = gl.createShader(type)
      resources.push(() => gl.deleteShader(s))
      gl.shaderSource(s, src)
      gl.compileShader(s)
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS))
        throw new Error(`field shader: ${gl.getShaderInfoLog(s)}`)
      return s
    }
    const link = (vs, fs) => {
      const p = gl.createProgram()
      resources.push(() => gl.deleteProgram(p))
      gl.attachShader(p, vs)
      gl.attachShader(p, fs)
      gl.linkProgram(p)
      if (!gl.getProgramParameter(p, gl.LINK_STATUS))
        throw new Error(`field program: ${gl.getProgramInfoLog(p)}`)
      return p
    }
    const vs = shader(gl.VERTEX_SHADER, VS)
    const program = fieldProg = link(vs, shader(gl.FRAGMENT_SHADER, FS))
    gl.useProgram(program)
    const buffer = gl.createBuffer()
    resources.push(() => gl.deleteBuffer(buffer))
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 3, -1, -1, 3]),
      gl.STATIC_DRAW
    )
    const loc = gl.getAttribLocation(program, 'a')
    gl.enableVertexAttribArray(loc)
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0)
    // a 256² xorshift noise texture; value noise is one bilinear fetch
    const noise = new Uint8Array(256 * 256)
    let seed = 0x9e3779b9
    for (let i = 0; i < noise.length; i++) {
      seed ^= seed << 13
      seed ^= seed >>> 17
      seed ^= seed << 5
      noise[i] = (seed >>> 0) & 255
    }
    gl.activeTexture(gl.TEXTURE0)
    const texture = gl.createTexture()
    resources.push(() => gl.deleteTexture(texture))
    gl.bindTexture(gl.TEXTURE_2D, texture)
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1)
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.R8,
      256,
      256,
      0,
      gl.RED,
      gl.UNSIGNED_BYTE,
      noise
    )
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT)
    for (const name of UNIFORMS) U[name] = gl.getUniformLocation(program, name)
    gl.uniform1i(U.uN, 0)

    // Optional FBO + blit program for 1-pass-per-cell round-dot rendering on real GPUs.
    const fb = gl.createFramebuffer?.()
    const ct = fb ? gl.createTexture?.() : null
    if (fb && ct) {
      try {
        const bp = link(vs, shader(gl.FRAGMENT_SHADER, BLIT_FS))
        gl.activeTexture(gl.TEXTURE1)
        gl.bindTexture(gl.TEXTURE_2D, ct)
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 2, 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
        gl.bindFramebuffer(gl.FRAMEBUFFER, fb)
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, ct, 0)
        const complete = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE
        gl.bindFramebuffer(gl.FRAMEBUFFER, null)
        gl.activeTexture(gl.TEXTURE0)
        if (complete) {
          fbo = fb
          cellTex = ct
          blitProg = bp
          cellW = 2
          cellH = 2
          resources.push(() => gl.deleteTexture(ct))
          resources.push(() => gl.deleteFramebuffer(fb))
          gl.useProgram(bp)
          for (const name of ['uCell', 'uSub', 'uDot', 'BG0', 'BG1']) BU[name] = gl.getUniformLocation(bp, name)
          gl.uniform1i(BU.uCell, 1)
          const bLoc = gl.getAttribLocation(bp, 'a')
          if (bLoc >= 0 && bLoc !== loc) {
            gl.enableVertexAttribArray(bLoc)
            gl.vertexAttribPointer(bLoc, 2, gl.FLOAT, false, 0, 0)
          }
          gl.useProgram(program)
        } else {
          gl.deleteTexture(ct)
          gl.deleteFramebuffer(fb)
        }
      } catch {
        gl.bindFramebuffer?.(gl.FRAMEBUFFER, null)
        gl.activeTexture?.(gl.TEXTURE0)
        gl.useProgram(program)
      }
    }
    return true
  }

  function init() {
    try {
      return initializeWebGL()
    } catch {
      releaseResources()
      return false
    }
  }

  function releaseResources() {
    for (const release of resources.reverse()) release()
    resources = []
    fieldProg = null
    blitProg = null
    fbo = null
    cellTex = null
    cellW = 0
    cellH = 0
  }

  // viewport px -> field coords for the fixed, full-viewport box (y up, unit = canvas height)
  const toP = (x, y) => [
    (x * st.W) / (st.cssW * st.H),
    1 - y / st.cssH,
  ]

  function resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 3)
    const cssW = st.cssW = box.clientWidth
    const cssH = st.cssH = box.clientHeight
    const cellCss = Math.max(0.5, st.tune.cell - (cssW < 640 ? 0.5 : 0) + st.boost)
    const cellDev = Math.max(1, Math.round(cellCss * dpr))
    // Round dots need an odd pixel grid per cell so every dot has a centered core; full-size cells stay one pixel.
    st.sub = st.tune.dot < 1 ? Math.min(5, Math.max(3, cellDev | 1)) : 1
    // Nearest-neighbor reduction from a 3px cell to 2px skips its center,
    // erasing every small dot. Filter only when shrinking the cell grid.
    if (st.sub > cellDev) canvas.classList.add('mb-downsample')
    else canvas.classList.remove('mb-downsample')
    const W = Math.ceil((cssW * dpr) / cellDev) * st.sub
    const H = Math.ceil((cssH * dpr) / cellDev) * st.sub
    if (!W || !H || !ok) return
    if (W !== st.W || H !== st.H) {
      st.W = W
      st.H = H
      canvas.width = W
      canvas.height = H
      gl.viewport(0, 0, W, H)
    }
    if (fbo && st.sub > 1) {
      const cw = W / st.sub
      const ch = H / st.sub
      if (cw !== cellW || ch !== cellH) {
        cellW = cw
        cellH = ch
        gl.activeTexture(gl.TEXTURE1)
        gl.bindTexture(gl.TEXTURE_2D, cellTex)
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, cw, ch, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
        gl.activeTexture(gl.TEXTURE0)
      }
    }
    measureCalm(true)
  }

  // The visible calm elements and the union of their rectangles.
  function resolveCalm() {
    const found = calmBox()
    const list = !found ? [] : typeof found[Symbol.iterator] === 'function' ? [...found] : [found]
    const els = []
    let r = null
    for (const el of list) {
      if (!el?.isConnected || el.closest('[hidden], [inert]')) continue
      const b = el.getBoundingClientRect()
      if (!(b.width > 0 && b.height > 0)) continue
      els.push(el)
      r = r ? { left: Math.min(r.left, b.left), top: Math.min(r.top, b.top), right: Math.max(r.right, b.right), bottom: Math.max(r.bottom, b.bottom) } : b
    }
    return { els, r }
  }
  // Follow whichever elements are calm now: a panel that hides or resizes
  // reports here, which re-resolves and rebinds to its successor.
  let calmEls = []
  const calmObserver = new ResizeObserver(() => measureCalm(false))
  function bindCalm(els) {
    if (els.length === calmEls.length && els.every((el, i) => el === calmEls[i])) return
    for (const el of calmEls) if (!els.includes(el)) calmObserver.unobserve(el)
    for (const el of els) if (!calmEls.includes(el)) calmObserver.observe(el)
    calmEls = els
  }

  function measureCalm(snap = true) {
    if (!alive) return
    const { els, r } = resolveCalm()
    bindCalm(els)
    if (!st.H) return
    if (!r) {
      st.calm = st.calmT = [-2, -2, -2, -2]
      kick()
      return
    }
    const pad = st.tune.calm
    const padX = st.cssW < 640 ? Math.min(pad, 10) : pad
    const padY = st.cssW < 640 ? Math.min(pad, 12) : pad
    const a = toP(r.left - padX, r.bottom + padY)
    const b = toP(r.right + padX, r.top - padY)
    st.calmT = [a[0], a[1], b[0], b[1]]
    if (snap || reduce) st.calm = st.calmT.slice()
    kick()
  }

  // Sweep the field to a new form and palette from `origin`, or switch at once.
  function sweep(form, pal, origin) {
    const prev = st.waves.at(-1)
    const [fromForm, fromPal] = prev ? [prev.form, prev.pal] : [st.form, st.pal]
    if (form === fromForm && pal === fromPal) return
    if (!origin || reduce || paused || !ok || !st.H) {
      st.waves = []
      st.form = form
      st.pal = pal
      kick()
      return
    }
    if (st.waves.length >= 2) Object.assign(st, settle(st.waves.shift()))
    const o = toP(origin[0], origin[1])
    const asp = st.W / st.H
    const far =
      Math.max(
        Math.hypot(o[0], o[1]),
        Math.hypot(asp - o[0], o[1]),
        Math.hypot(o[0], 1 - o[1]),
        Math.hypot(asp - o[0], 1 - o[1])
      ) + 0.2
    st.waves.push({ x: o[0], y: o[1], r: 0, form, pal, far, start: performance.now() })
    kick()
  }
  const settle = (w) => ({ form: w.form, pal: w.pal })
  const target = () => st.waves.at(-1) ?? st
  function setTheme(to, origin = null) {
    const pal = to === 'dark' ? 1 : 0
    sweep(st.formFollows ? defaultFormForPalette(pal) : target().form, pal, origin)
  }
  function setForm(to, origin = null) {
    const form = formIndexOf(fieldName(to))
    st.formFollows = false
    sweep(form, target().pal, origin)
  }

  function poke(x, y) {
    if (reduce || !ok || !st.H || paused) return
    const [px, py] = toP(x, y)
    if (st.tune.ripple <= 0) return
    st.rip.push({ x: px, y: py, start: performance.now() })
    if (st.rip.length > 4) st.rip.shift()
    st.energy = 1
    kick()
  }

  function pointer(x, y) {
    if (reduce || !ok || !st.H || paused) return
    const p = toP(x, y)
    if (st.pres.t < 0.5 && st.pres.x < 0.02) {
      snapSpring(st.px, p[0])
      snapSpring(st.py, p[1])
      snapSpring(st.vx, 0)
      snapSpring(st.vy, 0)
    }
    const dx = p[0] - st.px.t
    const dy = p[1] - st.py.t
    st.energy = Math.min(1, st.energy + Math.hypot(dx, dy) * 6)
    st.vx.t = Math.max(-2.5, Math.min(2.5, dx * 28))
    st.vy.t = Math.max(-2.5, Math.min(2.5, dy * 28))
    st.px.t = p[0]
    st.py.t = p[1]
    st.pres.t = 1
    kick()
  }

  function leave() {
    st.pres.t = 0
    st.vx.t = 0
    st.vy.t = 0
    kick()
  }

  function kick() {
    if (!raf && ok && alive && st.W && st.H && !document.hidden) {
      last = performance.now()
      raf = requestAnimationFrame(frame)
    }
  }

  // Adaptive cell size: if the GPU can't hold ~60fps, coarsen in bounded steps.
  const pf = { since: performance.now() + 700, iv: [], prev: 0 }
  function probe(now) {
    if (st.waves.length || paused || st.tune.speed === 0) {
      pf.since = now + 500
      pf.iv = []
    }
    if (st.boost >= 5 || now < pf.since) {
      pf.prev = now
      return
    }
    if (pf.prev) pf.iv.push(now - pf.prev)
    pf.prev = now
    if (pf.iv.length < 40) return
    const fastest = pf.iv
      .slice()
      .sort((a, b) => a - b)
      .slice(0, 37)
    const mean = fastest.reduce((x, y) => x + y, 0) / fastest.length
    pf.iv = []
    pf.since = now + 400
    if (mean > 17.8) {
      st.boost++
      resize()
    }
  }

  const waveU = (i) => {
    const w = st.waves[i]
    return w ? [w.x, w.y, w.r, 0] : [0, 0, -1, 0]
  }
  const waveT = (i) => {
    const w = st.waves[i]
    return w ? [w.form, w.pal] : [0, 0]
  }
  const R = new Float32Array(16)

  function draw(t) {
    const g = gl
    const k = st.tune
    const c = st.colors
    const useBlit = Boolean(fbo && blitProg && st.sub > 1)
    if (useBlit) {
      g.bindFramebuffer(g.FRAMEBUFFER, fbo)
      g.viewport(0, 0, cellW, cellH)
      g.useProgram(fieldProg)
    }
    g.uniform2f(U.uRes, useBlit ? cellW : st.W, useBlit ? cellH : st.H)
    g.uniform1f(U.uT, t)
    g.uniform1f(U.uAsp, st.W / st.H)
    g.uniform2f(U.uBase, st.form, st.pal)
    g.uniform1f(U.uPres, reduce ? 0 : st.pres.x * k.lens)
    g.uniform1f(U.uSub, useBlit ? 1 : st.sub)
    g.uniform1f(U.uDot, k.dot)
    g.uniform1f(U.uCount, k.count)
    g.uniform1f(U.uBal, k.balance)
    g.uniform1f(U.uLensR, k.lensReach)
    g.uniform1f(U.uRipS, k.ripple)
    g.uniform1f(U.uRipR, k.rippleReach)
    g.uniform2fv(U.uWT0, waveT(0))
    g.uniform2fv(U.uWT1, waveT(1))
    for (const [name, [l, d]] of [['BG', c.canvas], ['INK', c.ink], ['AS', c.primary], ['AA', c.secondary]]) {
      g.uniform3fv(U[`${name}0`], l)
      g.uniform3fv(U[`${name}1`], d)
    }
    g.uniform1f(U.uE, reduce ? 0 : st.energy)
    g.uniform2f(U.uPtr, st.px.x, st.py.x)
    g.uniform2f(U.uVel, reduce ? 0 : st.vx.x, reduce ? 0 : st.vy.x)
    g.uniform4fv(U.uW0, waveU(0))
    g.uniform4fv(U.uW1, waveU(1))
    g.uniform4fv(U.uCalm, st.calm)
    const now = performance.now()
    R.fill(0)
    st.rip.forEach((r, i) => {
      R[i * 4] = r.x
      R[i * 4 + 1] = r.y
      R[i * 4 + 2] = (now - r.start) / 1000
      R[i * 4 + 3] = 1
    })
    g.uniform4fv(U.uRip, R)
    g.drawArrays(g.TRIANGLES, 0, 3)
    if (useBlit) {
      g.bindFramebuffer(g.FRAMEBUFFER, null)
      g.viewport(0, 0, st.W, st.H)
      g.useProgram(blitProg)
      g.uniform1f(BU.uSub, st.sub)
      g.uniform1f(BU.uDot, k.dot)
      g.uniform3fv(BU.BG0, c.canvas[0])
      g.uniform3fv(BU.BG1, c.canvas[1])
      g.drawArrays(g.TRIANGLES, 0, 3)
      g.useProgram(fieldProg)
    }
    if (!canvas.classList.contains('ready')) canvas.classList.add('ready')
  }

  function frame(now) {
    raf = 0
    const dt = Math.min(0.05, Math.max(0, (now - last) / 1000))
    last = now
    let animating = !reduce && !paused
    if (animating) st.time += dt * st.tune.speed * (1 + st.energy * 0.75)
    const t = reduce ? 23 : st.time
    stepSpring(st.px, dt)
    stepSpring(st.py, dt)
    stepSpring(st.vx, dt)
    stepSpring(st.vy, dt)
    stepSpring(st.pres, dt)
    const decay = Math.exp(-dt * 4.5)
    st.vx.t *= decay
    st.vy.t *= decay
    st.energy *= Math.exp(-dt * 2.2)
    for (const w of st.waves) {
      const k = Math.min(1, Math.max(0, (now - w.start) / WAVE_MS))
      w.r = (1 - Math.pow(1 - k, 3)) * w.far
    }
    while (st.waves.length && now - st.waves[0].start >= WAVE_MS)
      Object.assign(st, settle(st.waves.shift()))
    st.rip = st.rip.filter((r) => now - r.start < 2600)
    const ease = 1 - Math.exp(-dt * 10)
    for (let i = 0; i < 4; i++)
      st.calm[i] += (st.calmT[i] - st.calm[i]) * ease
    draw(t)
    if (!reduce) probe(now)
    const calmMoving = st.calm.some((v, i) => Math.abs(v - st.calmT[i]) > 0.001)
    const pointerActive = st.pres.t > 0 || st.pres.x > 0.005 || Math.abs(st.vx.x) > 0.01 || Math.abs(st.vy.x) > 0.01 || st.energy > 0.005
    const needMore = !reduce && (
      st.waves.length > 0 ||
      (!paused && (st.tune.speed > 0 || st.rip.length > 0 || pointerActive || calmMoving))
    )
    if (needMore && alive && !document.hidden && !raf)
      raf = requestAnimationFrame(frame)
  }

  const onVisibility = () => {
    if (document.hidden) {
      if (raf) cancelAnimationFrame(raf)
      raf = 0
    } else {
      pf.since = performance.now() + 700
      pf.iv = []
      pf.prev = 0
      kick()
    }
  }
  const onLost = (e) => {
    e.preventDefault()
    if (raf) cancelAnimationFrame(raf)
    raf = 0
    ok = false
    resources = []
    fieldProg = null
    blitProg = null
    fbo = null
    cellTex = null
    cellW = 0
    cellH = 0
    canvas.classList.remove('ready')
  }
  const onRestored = () => {
    ok = init()
    st.W = 0
    resize()
  }
  const observer = new ResizeObserver(resize)
  const onScroll = () => measureCalm(true)
  const onMotion = ({ matches }) => {
    reduce = matches
    if (reduce) {
      if (st.waves.length) Object.assign(st, settle(st.waves.at(-1)))
      st.waves = []
      st.rip = []
      st.energy = 0
      snapSpring(st.pres, 0)
      snapSpring(st.vx, 0)
      snapSpring(st.vy, 0)
      st.calm = st.calmT.slice()
    }
    kick()
  }

  ok = init()
  if (ok) {
    canvas.addEventListener('webglcontextlost', onLost)
    canvas.addEventListener('webglcontextrestored', onRestored)
    document.addEventListener('visibilitychange', onVisibility)
    motion.addEventListener('change', onMotion)
    observer.observe(box)
    document.addEventListener('scroll', onScroll, { passive: true, capture: true })
    document.fonts?.ready.then(() => measureCalm(true))
    resize()
  }

  return {
    setTheme,
    setForm,
    /** Accent dots on paper and on slate as '#RRGGBB'; no arguments restores the source colors. */
    setAccent(light, dark) {
      paint(light ? { accent: [light, dark ?? light] } : {})
      kick()
    },
    /** Field colors as '#RRGGBB' pairs [paper, slate]: { canvas, ink, accent }; omitted roles keep the source. */
    setColors(colors) {
      paint(colors ?? {})
      kick()
    },
    /** Adjust any of FIELD_DEFAULTS; unknown keys are ignored, omitted ones keep their value. */
    tune(next = {}) {
      const before = st.tune
      st.tune = { ...before }
      for (const key of Object.keys(FIELD_DEFAULTS)) {
        const v = Number(next[key])
        if (key in next && Number.isFinite(v)) st.tune[key] = v
      }
      st.tune.count = Math.round(Math.min(10, Math.max(0, st.tune.count)))
      st.tune.dot = Math.min(1, Math.max(0.2, st.tune.dot))
      st.tune.cell = Math.min(12, Math.max(1, st.tune.cell))
      st.tune.speed = Math.min(5, Math.max(0, st.tune.speed))
      st.tune.balance = Math.min(1, Math.max(-1, st.tune.balance))
      st.tune.calm = Math.min(200, Math.max(0, st.tune.calm))
      st.tune.lens = Math.min(3, Math.max(0, st.tune.lens))
      st.tune.lensReach = Math.min(3, Math.max(0.25, st.tune.lensReach))
      st.tune.ripple = Math.min(3, Math.max(0, st.tune.ripple))
      st.tune.rippleReach = Math.min(3, Math.max(0.25, st.tune.rippleReach))
      if (before.cell !== st.tune.cell || (before.dot < 1) !== (st.tune.dot < 1)) {
        st.boost = 0
        st.W = 0
        resize()
      } else if (before.calm !== st.tune.calm) measureCalm(false)
      kick()
    },
    poke,
    pointer,
    leave,
    measureCalm,
    pause(on) {
      paused = Boolean(on)
      if (!paused) kick()
    },
    /** Read-only snapshot of live state for verification and diagnostics. */
    inspect() {
      const dest = target()
      return {
        ok,
        form: FIELD_FORMS[st.form],
        formIndex: st.form,
        targetForm: FIELD_FORMS[dest.form],
        palette: st.pal === 1 ? 'dark' : 'light',
        targetPalette: dest.pal === 1 ? 'dark' : 'light',
        formFollows: st.formFollows,
        waves: st.waves.length,
        ripples: st.rip.length,
        energy: st.energy,
        reduced: reduce,
        paused,
        width: st.W,
        height: st.H,
        sub: st.sub,
        tune: { ...st.tune },
        calm: st.calmT.slice(),
      }
    },
    destroy() {
      alive = false
      if (raf) cancelAnimationFrame(raf)
      raf = 0
      observer.disconnect()
      calmObserver.disconnect()
      calmEls = []
      document.removeEventListener('scroll', onScroll, { capture: true })
      canvas.removeEventListener('webglcontextlost', onLost)
      canvas.removeEventListener('webglcontextrestored', onRestored)
      document.removeEventListener('visibilitychange', onVisibility)
      motion.removeEventListener('change', onMotion)
      releaseResources()
      canvas.classList.remove('ready')
      canvas.classList.remove('mb-downsample')
    },
  }
}
