// Four prints for the same Paper Radio aperture. The ink is a uniform screen
// of square dots rather than an antialiased drawing scaled to fit.
(() => {
  const unit = x => Math.min(1, Math.max(0, x))
  function rand(i, key = 0) {
    const n = Math.sin(i * 287.6 + key * 253) * 49364
    return n - Math.floor(n)
  }
  function ridge(x, key, start = 4) {
    let height = 0
    for (let f = start; f <= 512; f *= 2) {
      const scaled = x * f, i = Math.floor(scaled), t = scaled - i
      height += ((1-t)*rand(i,key) + t*rand(i+1,key) - .5) * Math.pow(start/f, .76)
    }
    return height
  }
  function bayer(x, y) {
    let rank = 0
    for (let i=0; i<3; i++) {
      const a = x>>i&1, b = y>>i&1
      rank = rank*4 + ((a^b)*2+b)
    }
    return (rank+.5)/64
  }
  const rank = Array.from({length:64}, (_,i) => bayer(i%8, i>>3))
  function profile(points, x) {
    for (let i=1; i<points.length; i++) {
      const [right, end] = points[i]
      if (right < x) continue
      const [left, start] = points[i-1]
      return start + (end-start)*unit((x-left)/(right-left))
    }
    return points[points.length-1][1]
  }

  // In the comparison plate the left third reserved for the shortcut is
  // cropped away. The same normalized landscape fills each paper cutout.
  function print(canvas, art, theme, plate = false) {
    const w = canvas.clientWidth, h = canvas.clientHeight
    if (!w || !h) return
    const small = !plate && w<590
    const virtualWidth = plate ? w/.76 : w
    const right = plate ? 0 : small ? .32 : .22
    const pitch = small || plate ? 3 : 4
    const W = Math.ceil(w*2/pitch), H = Math.ceil(h*2/pitch)
    canvas.width = 2*w
    canvas.height = 2*h
    const g = canvas.getContext('2d')
    const dark = theme !== 'light'
    const ink = dark ? '#f5f0df' : '#24271e'
    const red = dark ? '#ed5934' : '#dc4320'
    const colors = [ink,red,
      dark?'#85b5a3':'#276552', dark?'#adcacc':'#346979',
      dark?'#e8af67':'#bf5c1c', dark?'#c2b98d':'#68633b']
    const opacity = new Float32Array(W*H)
    const color = new Uint8Array(W*H)
    const start = Math.floor(W*right)
    const A = W-start
    function dot(i,j,amount,c=0) {
      if(i<0||i>=W||j<0||j>=H) return
      const p=i+j*W
      opacity[p]=amount
      color[p]=c
    }
    function mark(u,y,density,c=0) { dot(start+Math.round(u*A),Math.round(y*H),density,c) }
    function stroke(ax,ay,bx,by,density,c=0) {
      const n = Math.ceil(Math.max(Math.abs(ax-bx)*A,Math.abs(ay-by)*H))||1
      for (let i=0;i<=n;i++) mark(ax+(bx-ax)*i/n,ay+(by-ay)*i/n,density,c)
    }
    function pine(u,ground,height,c,density,seed) {
      const base = Math.round(ground*H)
      const trunk = Math.round(start+u*A)
      const size = Math.ceil(height*H)
      for(let i=0;i<size;i++) {
        const t=i/size
        const row = base-size+i
        let width = Math.floor((.13*size*t+.4)*(.67+.43*rand(i,seed)+.28*Math.sin(i*1.82)))
        if (t>.9) width=0
        dot(trunk,row,density,c)
        for(let j=1;j<=width;j++){
          const y=row+Math.floor(j*.42)
          if (rand(i+j*13,seed)>.13) dot(trunk-j,y,density,c)
          if (rand(i+j*22,seed)>.14) dot(trunk+j,y,density,c)
        }
      }
    }
    function bird(x,y,size) {
      stroke(x-size,y-.014,x-size*.48,y-.016,.8)
      stroke(x-size*.48,y-.016,x,y,.96)
      stroke(x,y,x+size*.58,y-.029,.96)
      stroke(x+size*.58,y-.029,x+size,y-.03,.79)
    }

    if(art===0) {
      // Ember Field. Match the original ridgelines, solar disc and haze.
      for(let i=0;i<W;i++) {
        const x=plate ? .24+.76*i/W : i/W
        const hills=[0,1,2,3].map(k=>.5+k*.137+ridge(x,k+2)*.19+Math.sin(x*13+k*1.5)*.08+(small?.13:0)+.24*unit((.64-x)*4))
        for(let j=0;j<H;j++){
          const y=j/H
          const distance=Math.hypot((x-.746)*virtualWidth,(y-(small?.50:.409))*h)/(h*(small?.211:.256))
          const haze=unit(1-(distance-1)*.66)
          let pigment=1,density=distance<1?1:.28*haze*haze
          for(let k=0;k<4;k++)if(y>hills[k]){
            const dy=y-hills[k]
            pigment=0
            density=(.22+k*.13)*unit(1.1-dy*3.6)+.09*unit(1-dy*40)
            if(k===3)density=.76-unit(dy*3.9)*.48
          }
          density*=small?unit((x-.22)*2.5+y*.42):unit((x-.21)*3.5)
          dot(i,j,density,pigment)
        }
      }
    } else if(art===1) {
      // Three snow faces, a mist-filled saddle and two overlapping tree lines.
      const peaks=[[0,.63],[.14,.54],[.24,.39],[.29,.43],[.44,.1],[.47,.16],[.5,.142],[.637,.445],[.72,.27],[.81,.39],[.9,.25],[1,.47]]
      const bank = u=>.73 + .088*Math.cos(13*u-.85)+.052*ridge(u,40)-.22*unit((u-.63)*3)
      const edge = u=>.79+.21*Math.cos(6*u-1.9)-.23*unit((u-.7)*4)+.027*ridge(u,14)
      for(let i=start;i<W;i++) {
        const u=(i-start)/A
        const base=profile(peaks,u)+.06*ridge(u,14,24)
        const snow=.15+.07*ridge(u,23,16)+.09*Math.sin(u*24)
        const bankY=bank(u),edgeY=edge(u)
        const far=.59+.075*Math.cos(17*u)+.045*ridge(u,55)
        for(let j=0;j<H;j++) {
          const y=j/H, dy=y-base
          if(dy>0) {
            const crease = ridge(u-.19*dy,31,23)*.24 + .13*Math.sin(u*42-dy*5)
            const face = Math.sin(22*u-dy*4-1.41)+.7*Math.cos(54*u-dy*5)+crease*3
            let level = dy<snow && face<.45 ? .88 : .37+.18*face
            level*=unit(1.17-dy*2.4)
            dot(i,j,level)
          }
          if(y>far) dot(i,j,.38*unit(1-(y-far)*4),2)
          if(y>bankY) dot(i,j,.64*unit(1-(y-bankY)*3.5),2)
        }
      }
      for(let n=0;n<195;n++){
        const u=rand(n,24)
        pine(u,bank(u)+.024,.025+.096*rand(n,12),2,.65,n)
      }
      for(let i=start;i<W;i++) {
        const u=(i-start)/A
        const edgeY=edge(u)
        for(let j=Math.round(edgeY*H);j<H;j++)dot(i,j,.81-.17*(j/H-edgeY),0)
      }
      for(let n=0;n<120;n++) {
        const u=rand(n,39)
        const tall=u>.825?.24:u<.29?.18:.095
        pine(u,edge(u)+.028,.05+tall*rand(n,21),0,.93,n)
      }
      pine(.882,edge(.882)+.01,.374,0,1,892)
      pine(.968,edge(.968)+.01,.29,0,1,492)
      pine(.192,edge(.192)+.028,.35,0,.95,331)
      bird(.588,.212,.011)
      bird(.625,.173,.015)
    } else if(art===2) {
      // A break in the cliffs. A cedar-red sail on the water gives scale.
      const cliffs=[[0,.92],[.2,.9],[.3,.81],[.41,.86],[.53,.84],[.685,.75],[.7,.51],[.745,.467],[.773,.35],[.839,.34],[.868,.235],[.98,.155],[1,.136]]
      const island=[[0,.6],[.19,.52],[.295,.39],[.308,.33],[.342,.35],[.37,.45],[.43,.49],[.45,.594],[1,.59]]
      for(let i=start;i<W;i++){
        const u=(i-start)/A
        const crest=profile(cliffs,u)+.034*ridge(u,43,25)
        const distant=profile(island,u)+.028*ridge(u,13,28)
        for(let j=0;j<H;j++){
          const y=j/H
          const froth=.014*Math.sin(u*28+y*13)+.014*ridge(u,15,25)
          const breakline=.736+.073*Math.cos(u*12+1)+froth
          if(y>distant && y<.565)dot(i,j,.35+(y-distant)*.63,3)
          if(y>=.565){
            const line=rand(j,21)
            const ripple=Math.sin(u*(16+line*58)+rand(j,1)*70)+.38*Math.cos(u*189+line*93)
            const zone = y<breakline?.31:.55
            dot(i,j,.08+zone+.2*ripple+.16*Math.sin(104*y),3)
            if(y<.576 || Math.abs(y-breakline)<.027 || Math.abs(y-(.91+.041*Math.cos(u*14)+froth))<.021)dot(i,j,.79+.21*ripple,0)
            if(Math.abs(u-.525)<.054+.024*ripple && y<.79 && line>.57) dot(i,j,.66,1)
          }
          if(y>=crest){
            const face=ridge(u-.037*y,2,25)+.57*Math.sin(u*160-y*5)
            dot(i,j,.52+.21*face+.16*Math.sin(y*27+u*3),0)
            if(y-crest<.04)dot(i,j,.88,0)
          }
        }
      }
      stroke(.534,.258,.534,.65,1)
      for(let j=Math.round(H*.29);j<H*.612;j++){
        const d=(j/H-.29)/.32
        for(let i=Math.round(-.064*d*A);i<-.005*A;i++)dot(start+Math.round(.534*A)+i,j,1,1)
        if(d>.26)for(let i=Math.ceil(.006*A);i<.048*(d-.26)*A;i++)dot(start+Math.round(.534*A)+i,j,.98,0)
      }
      for(let k=0;k<4;k++)stroke(.467+k*.004,.636+k/H,.59-k*.008,.629+k/H,1)
      bird(.735,.205,.019);bird(.637,.312,.015);bird(.692,.246,.01)
    } else {
      // Cut fields curl around a single hill. Contours tighten in the
      // distance and wrap in opposite directions across the valley.
      const terraces=(u,k)=>.501+.028*k+.0029*k*k +(.032+.009*k)*Math.sin(10*u-k*.29)+.028*Math.sin(u*19+k*.34)-.084*Math.sin(u*5+2)
      const summit=u=>.315-.106*Math.cos(u*12-.28)+.042*ridge(u,31)
      const second=u=>.406+.088*Math.cos(u*9+1.3)+.032*ridge(u,64)
      for(let i=start;i<W;i++){
        const u=(i-start)/A, hill=summit(u), foreground=second(u)
        const rows=Array.from({length:14},(_,k)=>terraces(u,k)).sort((a,b)=>a-b)
        for(let j=0;j<H;j++){
          const y=j/H
          if(y>hill)dot(i,j,.255*unit(1.2-(y-hill)*4.5),0)
          if(y>foreground)dot(i,j,.53*unit(1.1-(y-foreground)*6),5)
          const k=rows.findIndex(level=>level>y)-1
          if(k<0)continue
          const v=(y-rows[k])/(rows[k+1]-rows[k])
          const tone=.24+.27*(1+Math.sin(k*4.3+u*4))
          const orange=k===3 || k===4 || k===9
          dot(i,j,v<.16?.94:v<.26?.04:orange?.96:tone+.085,v<.26?0:orange?4:5)
        }
      }
      for(const [u,size] of [[.718,.148],[.74,.118],[.763,.205],[.789,.14],[.824,.104],[.333,.14],[.356,.102]]){
        pine(u,terraces(u,1)+.01,size,0,.94,u)
      }
      // Small farmhouse on the crest. Use solid tiles and unprinted doors.
      const home=.612, base=terraces(home,0)-.005, w=.056
      const tall=Math.min(.145,w*A/H)
      for(let i=Math.round((home-w)*A);i<=(home+w)*A;i++){
        const u=i/A, dx=Math.abs((u-home)/w)
        if(dx<.74) {
          for(let j=Math.round(H*(base-tall*.61));j<H*(base+.012);j++){
            const light=Math.abs(u-home+.012)<.004 || Math.abs(u-home-.019)<.006
            dot(i+start,j,light&&j>H*(base-tall*.37)?0:.94)
          }
        }
        const eaves=base-tall*(.51+.1*dx**3)
        const roof=base-tall*(1.11-.55*Math.max(0,(dx-.48)/.52))
        for(let j=Math.round(roof*H);j<=eaves*H+1;j++)dot(i+start,j,1,1)
      }
      stroke(home-.036,base-tall*1.14,home+.036,base-tall*1.14,1,1)
      // Long broken mist bands soften the distant terraces.
      for(let n=0;n<42;n++){
        const y=.225+rand(n,82)*.196
        const x=.05+rand(n,45)*.27
        stroke(x,y,x+.075+rand(n,51)*.115,y,.08*rand(n,7),0)
      }
    }
    for(let i=start;i<W;i++){
      const u=(i-start)/A
      const fade=art===0?1:unit((u-(small?.085:0))*(small?5.6:4.5))
      for(let j=0;j<H;j++) {
        const p=j*W+i,amount=opacity[p]*fade
        if(amount<=rank[(i&7)+8*(j&7)])continue
        g.fillStyle=colors[color[p]]
        const side=color[p]===1 && opacity[p]>.94?pitch:pitch-1
        g.fillRect(i*pitch,j*pitch,side,side)
      }
    }
  }
  window.printLandscape=print
})()
