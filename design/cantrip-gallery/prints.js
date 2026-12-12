// Each plate is its own drawing. Pigments are encoded in the three channels
// of a small proof canvas, then separated into warm black, vermilion and ochre
// on a single ordered screen. Rerender at the actual width to keep dots sharp.
(() => {
  const library = [
    ['Ember Field','Sun'], ['The Threshold','Spells'], ['Fire Poppies','Wild'],
    ['Still Water','Sun'], ['Totality','Orbit'], ['Cloud Country','Sky'],
    ['Saffron River','Sun'], ['Turn of the Tide','Wild'], ['The Observatory','Form'],
    ['Tangerine','Sun'], ['One Small Spell','Spells'], ['The Wanderers','Sky'],
    ['Cinder Cone','Sun'], ['Gravity Well','Orbit'], ['Windfall','Wild'],
    ['Folding Light','Form'], ['Rain Shadow','Sky'], ['The Floating Isles','Spells'],
    ['Golden Hour','Sun'], ['Lantern Festival','Spells'], ['Gossamer','Wild'],
    ['First Contact','Orbit'], ['Paper Crane','Form'], ['Murmuration','Sky'],
    ['Solar Sails','Orbit'], ['Book of Sparks','Spells'], ['Seed Flight','Wild'],
    ['Updraft','Sky'], ['Echo Chamber','Form'], ['A Long Way Home','Spells'],
    ['Wake','Orbit'], ['Song Lines','Form'], ['Harvest','Wild'],
    ['Edge of the World','Sky'], ['Phases','Orbit'], ['Stone Garden','Form'],
    ['Burning Mist','Mist'], ['The Three Steps','Mist'], ['Shrouded Peak','Mist'],
    ['First Spark','Mist'], ['Dark Mirror','Mist'], ['Ember Crown','Mist']
  ]
  const {abs,sin,cos,PI,sqrt,min,max,pow,exp} = Math
  const TAU = 2*PI
  const sat = x=>min(1,max(0,x))
  const screen = Array.from({length:64}, (_,i)=>{
    let v=0
    for(let bit=0;bit<3;bit++){
      const x=i>>bit&1, y=i>>(bit+3)&1
      v=v*4+((x^y)*2+y)
    }
    return (v+.5)/64
  })
  function press(canvas, plate, theme, proof=false){
    if(!plate) return printLandscape(canvas,0,theme,proof)
    const w=canvas.clientWidth, h=canvas.clientHeight
    if(!w||!h||!library[plate]) return
    const compact=!proof && w<590
    const pitch=proof ? w>620?4:3 : compact?3:4
    const W=Math.ceil(2*w/pitch), H=Math.ceil(2*h/pitch)
    const margin=proof ? 0 : Math.floor(W*(compact?.385:.245))
    const A=W-margin
    const surface=document.createElement('canvas')
    surface.width=A; surface.height=H
    const g=surface.getContext('2d',{willReadFrequently:true})
    // A narrow aperture crops the margins. Wide ones extend the drawing.
    const sy=H/100, sx=sy*(compact?.90:1)
    g.setTransform(sx,0,0,sy,A*.5-sx*(compact?164:150),0)
    let seed=205322+plate*193
    const r=(scale=1)=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296)*scale
    const val=(n)=>Math.round(255*sat(n))
    const ink=q=>'rgb('+val(q)+',0,0)'
    const red=q=>'rgb(0,'+val(q)+',0)'
    const gold=q=>'rgb(0,0,'+val(q)+')'
    const white=ink(1), fire=red(1), paper=ink(0)
    function draw(path,c,line=0){
      const p=typeof path==='string'?new Path2D(path):path
      if(line){g.strokeStyle=c; g.lineWidth=line; g.stroke(p)}
      else{g.fillStyle=c; g.fill(p)}
    }
    function oval(x,y,rx,ry,c,line=0,a=0){
      const p=new Path2D()
      p.ellipse(x,y,rx,ry,a,0,TAU)
      draw(p,c,line)
    }
    const disc=(x,y,r,c,line=0)=>oval(x,y,r,r,c,line)
    function grad(x,y,X,Y,...inks){
      const v=g.createLinearGradient(x,y,X,Y)
      inks.forEach((c,i)=>v.addColorStop(i/(inks.length-1),c))
      return v
    }
    const fill=(y,Y,...inks)=>grad(0,y,0,Y,...inks)
    function haze(x,y,size,c=red,q=.56){
      const fog=g.createRadialGradient(x,y,0,x,y,size)
      fog.addColorStop(0,c(q)); fog.addColorStop(.5,c(q*.37));fog.addColorStop(1,'transparent')
      disc(x,y,size,fog)
    }
    function line(x,y,X,Y,c=white,n=.85){
      const p=new Path2D();p.moveTo(x,y);p.lineTo(X,Y);draw(p,c,n)
    }
    function points(coords,c,n=0){
      const p=new Path2D()
      for(let i=0;i<coords.length;i+=2)p.lineTo(coords[i],coords[i+1])
      draw(p,c,n)
    }
    function local(x,y,angle,scale,fn){
      g.save()
      g.translate(x,y)
      g.rotate(angle);g.scale(scale,scale)
      fn()
      g.restore()
    }
    function spark(x,y,size,c=white){
      local(x,y,0,size,()=>draw('M0 -1 Q0 0 .68 0 Q0 0 0 1 Q0 0 -.68 0 Q0 0 0 -1',c))
    }
    function scatter(x,y,dx,dy,n,c=white,scale=1){
      for(let i=0;i<n;i++){
        const u=x+(r()-r())*dx, v=y+(r()-r())*dy
        if(i%23===0)spark(u,v,(1.6+r(3.2))*scale,c)
        else disc(u,v,(.3+r(.63))*scale,c)
      }
    }
    function solar(x,y,radius){
      haze(x,y,2.18*radius)
      disc(x,y,radius,fire)
    }
    function ridge(fn,c,rough=1.6,edge=null){
      const p=new Path2D()
      let drift=0
      for(let i=-80;i<=390;i++){
        drift=drift*.86+(r()-.5)*rough
        p.lineTo(i,fn(i)+drift+(r()-.5)*rough*.6)
      }
      if(edge)draw(p,edge,1.7)
      p.lineTo(390,130);p.lineTo(-80,130);draw(p,c)
    }
    function layers(k=0,y=57,shade=ink){
      for(let j=0;j<4;j++){
        const b=y+j*12
        ridge(x=>b+7*sin(x*.032+k+j*1.6)+5*cos(x*.064-k+j)+2*sin(x*.16+j*2),
          fill(b-7,b+15,shade(.38+.17*j),shade(.05+.075*j)),1.9)
      }
    }
    function vapour(x,y,span,n=55,color=ink){
      for(let i=0;i<n;i++){
        const X=x+span*(r()-r()),Y=y+(r()-r())*8
        line(X,Y,X+3+r(35),Y,color(.1+r(.28)),.5+r(1.4))
      }
    }
    function water(y,x,width,c=red){
      draw('M-90 '+y+'H390V110H-90Z',fill(y,102,ink(.27),ink(.02)))
      for(let i=0;i<330;i++){
        const X=r(370)-30, Y=y+r(102-y)
        line(X,Y,X+1+r(23),Y,ink(r(.46)),.6+r())
      }
      for(let j=0;j<95;j++){
        const Y=y+r(100-y), q=(Y-y)/(102-y)
        const X=x+(r()-r())*width*(1+q*.4)
        line(X,Y,X+1+r(width*.6),Y,c(.97-.54*q+r(.31)),.65+r(1.4))
      }
    }
    function bird(x,y,s,a=0,c=white){
      local(x,y,a,s,()=>draw('M-10 -3Q-5 -4 0 -1 Q4 -5 10 -4 Q3 -2 0 1 Q-4 -2 -10 -3',c))
    }
    const flock=(x,y,scale=1)=>[[0,0,1],[16,4,.7],[-20,-6,.84],[-5,10,.48]].forEach(([u,v,s])=>bird(x+u*scale,y+v*scale,s*scale,-.2+r(.4)))
    function pinwheel(x,y,radius,count,c=white,inner=0){
      for(let k=0;k<count;k++){
        const a=k/count*TAU, d=radius*(.65+r(.35))
        line(x+cos(a)*inner,y+sin(a)*inner,x+cos(a)*d,y+sin(a)*d,c,.65)
      }
    }
    function split(x,y,dx,dy,h,c,d){
      points([x,y,x+dx,y+dy,x,y+h],c)
      points([x,y,x-dx,y+dy,x,y+h],d)
    }
    switch(plate){
      case 1: { // A door cut through the hillside. A lit path leads down to it.
        haze(180,38,68)
        layers(1,61)
        draw('M157 71V35a23 23 0 0 1 46 0V71Z',fill(12,69,fire,red(.93),red(.58)))
        draw('M150 71V35a30 30 0 0 1 60 0V71',red(.73),.98)
        draw('M163 70V36a17 17 0 0 1 34 0V70Z',fill(23,70,paper,ink(.02),ink(.44)))
        spark(180,40,8); scatter(180,40,16,15,11)
        ridge(x=>69+6*sin(.043*x)+3*cos(x*.11),fill(62,100,ink(.87),ink(.11)),.68)
        for(let j=0;j<10;j++){
          const y=74+j*1.58+j*j*.17,d=4+j*j*.62
          line(177-d,y,182+d*.56,y,fire,1.15+j*.09)
        }
        break
      }
      case 2: { // Poppy petals are individually creased and backlit.
        for(let k=0;k<95;k++){
          const x=r(360)-20,y=60+r(52)
          draw('M'+x+' 108q'+(r(60)-30)+' -20 '+(r(44)-22)+' '+(y-108),ink(.22+r(.5)),1.7)
        }
        for(const [x,y,s,a] of [[77,61,.63,-.58],[242,54,.72,.4],[127,56,.79,-.37],[179,35,1.09,.08],[275,80,.43,.3]]){
          draw('M'+x+' '+y+'q'+(-a*37-9)+' 25 '+(-a*61)+' 85',white,1.7*s)
          local(x-a*15-4,y+28,a-.4,s,()=>{
            draw('M0 0Q8 -13 23 -7Q8 -4 0 0M0 1Q-12 1 -13 -18Q-1 -14 0 1',ink(.79))
          })
          local(x,y,a,s,()=>{
            for(let i=0;i<5;i++)local(0,0,i*1.257,.78+r(.38),()=>{
              draw('M0 2Q-21 -10 -11 -20Q-8 -26 -3 -24Q2 -29 9 -23Q18 -20 15 -13L0 2',fill(-25,0,fire,fire,red(.62)))
              for(let j=-10;j<10;j+=5)line(0,1,j,-10-r(8),red(.43),.92)
            })
            disc(0,0,7,paper);pinwheel(0,0,9,18,white,4);disc(0,0,3,gold(1))
          })
        }
        break
      }
      case 3:
        solar(153,41,28)
        vapour(104,33,66,22)
        ridge(x=>63-22*exp(-(((x-48)/64)**2))-33*exp(-(((x-289)/53)**2)),fill(22,62,ink(.68),ink(.09)),1.5)
        water(60,150,28)
        flock(225,31,.7)
        break
      case 4:
        haze(155,49,64,red,.85)
        pinwheel(155,49,61,172,red(.6),27)
        disc(155,49,32,fire);disc(157,47,30.9,paper)
        spark(133,72,8)
        for(let j=0;j<5;j++)disc(155+(j-2)*49,49+(j-2)*15,j===2?0:1.7,gold(.97))
        scatter(152,49,172,66,116,white,.72)
        break
      case 5: { // A bank of cumulonimbus, each rim cut out of the last.
        solar(135,39,24)
        for(let k=0;k<3;k++){
          const y=50+k*16
          for(let i=0;i<30;i++){
            const x=i*12-20,rr=9+r(17)
            const rise=42*exp(-(((x-216-k*19)/33)**2))+16*exp(-(((x-60)/46)**2))
            const Y=y-rise+rr+r(8)
            disc(x,Y,rr,fill(Y-rr,Y+4,ink(.93-k*.06),ink(.3),ink(.055)))
          }
        }
        flock(82,28,.81)
        break
      }
      case 6:
        solar(205,28,16)
        layers(4,44)
        ridge(x=>61+4*sin(x*.056),fill(58,110,ink(.33),ink(.06)),.8)
        draw('M201 58Q100 63 184 66C282 70 77 80 192 87Q223 90 239 104H145C78 78 231 74 168 69Q84 62 201 58',fill(58,105,red(.57),fire,fire))
        ridge(x=>108-55*exp(-(((x-25)/65)**2))-49*exp(-(((x-330)/65)**2)),fill(45,105,ink(.87),ink(.27)),2.6)
        break
      case 7: { // Two koi missing one another by a fin's breadth.
        for(let k=0;k<9;k++)oval(163,56,60+k*13,19+k*4,ink(.4-k*.04),.9,-.19)
        for(const [x,y,a,c] of [[90,56,-.27,red],[240,49,2.83,ink]])local(x,y,a,.84,()=>{
          draw('M0 0C1 -18 30 -21 57 -11Q82 1 101 3Q117 4 128 -13Q127 6 113 9Q119 13 123 25Q113 11 96 9C50 3 9 28 0 0',fill(-12,14,c(.85),c(1),c(.77)))
          draw('M23 -8Q34 -31 53 -28L47 -11M19 5Q36 28 49 22L40 8',c(.73))
          for(let j=0;j<6;j++)oval(32+j*10,-2+sin(j*5)*5,4+r(4),3+r(5),j%2?paper:c(.46))
          disc(10,-6,2.5,paper);disc(10,-6,.85,white)
        })
        for(let k=0;k<13;k++)disc(56+r(221),r(90),r(2.7),ink(.61),.85)
        break
      }
      case 8:
        haze(177,50,58,gold)
        for(let i=1;i<8;i++)oval(171,49,125-i*11.9,19+i*3.4,ink(.6),.85,i*.34-.88)
        for(let j=0;j<38;j++){
          const a=TAU*j/38
          line(171+cos(a)*37,49+sin(a)*37,171+cos(a)*41,49+sin(a)*41,gold(.8))
        }
        disc(171,49,17,fire);disc(165,43,11,paper);spark(165,43,5)
        disc(83,65,5.5,white);disc(248,42,3.5,fire)
        break
      case 9:
        solar(172,73,66)
        for(let k=0;k<12;k++)line(86,24+5*k,251,24+5*k,paper,.5+k*.38)
        ridge(x=>68+11*sin(.019*x-1)+6*cos(.06*x),fill(55,92,ink(.83),ink(.1)),1.4)
        ridge(x=>84+14*cos(x*.032-5.6),fill(71,112,ink(.85),ink(.2)),1.8)
        break
      case 10:
        haze(175,30,44)
        scatter(175,30,50,31,55,gold(.95))
        split(175,6,13,23,43,red(.65),fire)
        points([175,6,180,28,162,29],gold(.95))
        line(162,29,188,29,paper)
        spark(192,15,6);spark(153,26,4)
        draw('M31 93L97 75Q106 64 140 64L169 59Q178 60 169 66L147 71L181 70L222 52Q228 52 224 57L189 80L141 92L104 92L76 105H31Z',grad(147,60,147,104,white,ink(.68),ink(.15)))
        draw('M155 68L193 59L210 48Q214 47 213 52L194 65L176 70Z',ink(.8))
        draw('M113 81Q129 73 143 78M142 72L156 73M182 72L203 65',paper,1)
        line(90,79,103,97,fire,3)
        break
      case 11:
        vapour(235,28,87);vapour(116,44,86,31)
        layers(3,83)
        for(const [x,y,s] of [[92,39,.56],[246,48,.38],[176,32,1.13]])local(x,y,0,s,()=>{
          draw('M0 27C-3 20 -20 10 -20 -2a20 20 0 0 1 40 0C20 9 3 20 0 27',fire)
          draw('M0 27C-1 16 -12 8 -12 -2Q-12 -20 0 -22Q12 -20 12 -2C12 8 1 16 0 27',ink(.89))
          draw('M0 27Q-8 -17 0 -22Q8 -17 0 27',red(.91))
          line(-4,24,-2,31,white);line(4,24,2,31,white)
          points([-3,30,3,30,2,35,-2,35],white)
        })
        break
      case 12: {
        haze(178,28,60,red)
        for(let i=0;i<140;i++){
          const t=r(),x=173+t*(r()-r())*120,y=31-t*33
          line(x,y,x+r(3),y+2,red(.45+r(.5)),.8)
        }
        ridge(x=>30+abs(x-176)*.53,fill(30,98,ink(.71),ink(.12)),2)
        for(let i=0;i<56;i++){
          const x=167+r(19),d=x-176
          const X=x+8*d+r(32)-16
          line(x,30+r(8),X,90+r(23),ink(r(.45)),1+r(3))
        }
        for(let k=0;k<4;k++){
          const p=new Path2D()
          let x=171+r(12)
          for(let j=31;j<96;j++){
            x+=r(4)-1.9+k*.22
            p.lineTo(x,j)
          }
          draw(p,fire,1+r(2))
        }
        ridge(x=>90+7*cos(x*.038),fill(81,108,ink(.65),paper),1.8)
        break
      }
      case 13: {
        local(165,51,-.21,1,()=>{
          for(let k=0;k<80;k++){
            const x=28+r(104)
            oval(0,0,x,3+x*.075,k%3?red(r(.7)):gold(r()),1.2)
          }
          disc(0,0,35,paper)
          disc(0,0,32,fill(-33,33,fire,red(.9),red(.22)),5)
          disc(0,0,35,red(.52),1)
          for(let k=0;k<19;k++){
            const d=r(6)
            const path='M-105 '+d+'Q-41 '+d+' -31 '+(10+d)+'Q0 '+(32+d)+' 31 '+(10+d)+'Q41 '+d+' 102 '+d
            draw(path,k%3?red(.8):gold(1),1.4)
          }
        })
        scatter(174,50,160,68,90,white,.65)
        break
      }
      case 14: {
        ridge(x=>90-9*cos(x*.03),fill(80,103,ink(.8),ink(.05)),1.2)
        draw('M203 92Q214 78 201 54L173 35L202 49L192 20L210 44L233 24L211 57Q209 76 222 87Z',ink(.93))
        for(const [x,y,size] of [[149,33,23],[175,24,28],[201,19,28],[223,24,25],[248,31,20],[207,35,17],[124,39,12]]){
          line(207,51,x,y,ink(.71),2.4)
          for(let i=0;i<89;i++){
            disc(x+(r()-r())*size,y+(r()-r())*size*.53,.9+r(4),r()>.965?gold(.9):red(.53+r(.64)))
          }
        }
        for(let j=0;j<64;j++)oval(122-r(90),28+r(58),1+r(2),.72,fire,0,r(PI))
        break
      }
      case 15:
        for(let j=0;j<8;j++){
          const x=37+j*26,y=44+19*cos(j*.91)
          points([x,y,x+41,y-27,x+27,y+39],grad(x,y,x+28,y+30,ink(.92),ink(.08)))
          points([x+41,y-27,x+59,y+26,x+27,y+39],grad(x,y,x+53,y+19,j===4||j===5?fire:ink(.53),j===4||j===5?red(.67):ink(.12)))
          line(x,y,x+41,y-27,white)
        }
        break
      case 16:
        for(let k=0;k<260;k++){
          const x=8+r(280),y=r(72)
          line(x,y,x-8,y+16,ink(.06+r(.3)),.88)
        }
        for(let j=0;j<4;j++)disc(161,85,73-j*5,[red(.94),red(.62),gold(.8),ink(.44)][j],3.7)
        layers(4,63)
        break
      case 17:
        vapour(132,50,120);vapour(190,84,136)
        for(const [x,y,s] of [[71,52,.51],[263,26,.48],[171,34,1.12]])local(x,y,0,s,()=>{
          draw('M-53 6L-40 17L-33 18L-27 34L-22 30L-4 50L2 42L8 46L14 24L25 31L39 12L51 7Z',fill(6,49,ink(.74),ink(.1)))
          for(let n=0;n<9;n++){
            const u=r(56)-28
            line(u,6,u*.75,r(19)+14,ink(.21+r(.4)),1+r(5))
          }
          oval(0,6,53,6,ink(.84))
          for(let j=0;j<6;j++)disc(-9+r(29),-6-r(7),5+r(6),red(.63+r(.37)))
          line(2,5,3,-9,white,1.7)
          for(let k=0;k<6;k++)line(-20+k,7,-20+k,34+r(29),ink(.7),1)
        })
        flock(118,16,.5)
        break
      case 18:
        solar(108,46,16)
        for(let j=0;j<4;j++){
          const y=60+j*10
          ridge(x=>y+22*cos(x*.018+j*.76)+4*sin(x*.031+j*.5),fill(y-21,y+18,j===2?gold(.98):ink(.74),ink(.05)),.31)
        }
        for(let i=0;i<65;i++){
          const x=184+r(90),y=52+r(32)
          line(x,y,x+9,y-2,gold(.39),.77)
        }
        break
      case 19:
        haze(176,54,57)
        for(let j=0;j<43;j++){
          const x=30+r(263), y=8+r(93), s=.06+r(.33)
          local(x,y,r(.5)-.25,s,()=>{
            draw('M-14 -20H14L11 16H-11Z',red(.71+r(.28)))
            line(-10,15,10,15,gold(.9),3)
          })
        }
        for(const [x,y,s] of [[228,30,.66],[111,74,.51],[163,43,1.18]])local(x,y,-.12,s,()=>{
          draw('M-16 -17Q0 -21 16 -17L12 18H-12Z',fill(-17,17,red(.75),fire,gold(.95)))
          oval(0,18,12,3,paper);oval(0,17,10,2,gold(1))
          line(-8,-18,-6,15,red(.5));line(9,-18,6,15,red(.5))
        })
        break
      case 20:
        water(81,162,21)
        local(169,51,-.28,1,()=>{
          for(const sign of [-1,1]){
            g.save();g.scale(sign,1)
            for(const k of [-1,1]){
              const p=k<0?'M0 0C28 -36 83 -47 67 -26C60 -15 26 -3 0 0':'M0 0C30 -5 78 -5 58 9Q40 18 0 0'
              draw(p,grad(6,0,58,-8,ink(.57),ink(.08)))
              draw(p,white,1)
              for(let j=6;j<=59;j+=4)line(0,0,j,k<0?-2-j*.48:5+j*.06,ink(.54),.72)
            }
            g.restore()
          }
          line(0,-9,0,34,fire,3.8)
          for(let j=0;j<10;j++)line(-2,j*3.5,2,j*3.5,paper,.65)
          disc(0,-7,4.6,fire);disc(-2,-10,2,white);disc(2,-10,2,white)
        })
        break
      case 21:
        haze(196,31,45)
        scatter(140,30,155,50,98,white,.71)
        disc(188,35,20,fire)
        disc(159,398,350,fill(47,98,white,ink(.26),paper))
        disc(159,398,350,gold(.99),1.55)
        for(let i=0;i<230;i++){
          const x=r(345)-20,y=53+r(48)
          if((x-159)**2+(y-398)**2<342**2)line(x,y,x+4+r(16),y+(x-159)*.026,ink(r(.36)),.5+r(2))
        }
        break
      case 22:
        for(let i=0;i<6;i++)oval(173,87,28+i*13,2+i*1.8,ink(.5-i*.07),.82)
        points([45,49,145,52,129,71],ink(.56))
        points([119,53,147,10,172,53,129,71],fill(11,71,white,ink(.34)))
        points([129,71,208,25,202,57],fire)
        points([129,71,202,57,178,71],red(.61))
        points([176,70,224,21,245,25,226,29],white)
        points([177,70,226,29,201,65],ink(.64))
        line(122,52,147,10,white)
        break
      case 23:
        solar(101,47,21)
        for(let i=0;i<148;i++){
          const x=r(225)+40,y=44+19*sin(x*.027)+(r()-r())*(8+34*(x/280))
          bird(x,y,.24+r(.31),-.5+r(1.2),Math.hypot(x-101,y-47)<21?paper:ink(.72+r(.31)))
        }
        flock(145,75,1.06);flock(250,28,.8)
        break
      case 24:
        scatter(170,42,174,67,80,white,.7)
        local(158,48,-.22,1,()=>{
          for(let k=0;k<6;k++)oval(0,0,74+k*8,11+k*1.6,ink(.88-.11*k),1.45)
          disc(0,0,35,fill(-35,31,fire,red(.85),red(.19)))
          for(let i=0;i<20;i++)line(-25,-19+r(44),24,-18+r(38),red(.51),1.1)
          for(let k=0;k<6;k++){
            const p=new Path2D()
            p.ellipse(0,0,74+k*8,11+k*1.6,0,0,PI)
            draw(p,k===0?white:ink(.88-.09*k),1.6)
          }
        })
        break
      case 25:
        haze(165,51,51)
        for(let i=0;i<80;i++){
          const x=164+(r()-r())*88,y=67-r(54)
          line(165+(x-165)*.24,67,x,y,red(r(.57)))
          if(i%9===0)spark(x,y,r(3)+2)
        }
        split(165,5,10,15,37,red(.65),fire)
        for(const s of [-1,1]){
          g.save();g.translate(165,74);g.scale(s,1)
          for(let k=6;k>=0;k--){
            const p='M0 4Q39 '+(-35+k*6)+' 74 '+(-21+k*4)+'L87 '+(3+k*2)+'Q25 '+(-5+k*4)+' 0 18Z'
            draw(p,k===6?fire:fill(-19,16,white,ink(.63)))
            draw(p,paper,1.1)
          }
          for(let k=0;k<5;k++)draw('M17 '+(k*2.6)+'q20 -15 47 -11',ink(.24),1.2)
          g.restore()
        }
        break
      case 26: {
        draw('M102 110Q137 72 111 39',ink(.77),2)
        disc(111,40,20,red(.17))
        for(let j=0;j<66;j++){
          const a=r(TAU),length=11+r(16)
          if(cos(a)>.52 && r()>.28)continue
          const x=111+cos(a)*length,y=40+sin(a)*length
          line(111,40,x,y,ink(.6))
          disc(x,y,1+r(1.5),ink(.93))
        }
        disc(111,40,5,fire)
        for(let j=0;j<19;j++)local(138+r(136),7+r(72),r(1.7)-.55,.72+r(.59),()=>{
          line(0,0,10,-3,j%4?white:fire)
          for(let k=-3;k<=3;k++)line(10,-3,14,-4+k,j%4?white:fire,.77)
        })
        break
      }
      case 27:
        solar(208,27,15)
        for(let i=0;i<4;i++){
          const off=i*11
          const p='M0 '+(115+off)+'Q128 '+(-41+off)+' 174 '+(47+off)+'T320 '+(21+off)+'V160H0Z'
          draw(p,fill(10+off,81+off,ink(.87),ink(.06)))
          draw(p,ink(.69),1.3)
        }
        bird(144,16,1.45,.21);bird(119,24,.81,-.24)
        break
      case 28:
        for(let n=0;n<22;n++){
          const d=4+n*4.5
          for(let x=20;x<320;x+=1){
            const y=50+26*cos(PI*(x-167)/d)*exp(-(((x-167)/d)**2))
            const a=(x-167)/d
            if(abs(a)>1.6)continue
            const X=166+a*d, Y=50+(y-50)*.54+(n-11)*2.5
            disc(X,Y,.69,n===11||n===12?fire:ink(.88-abs(n-11)*.05))
          }
        }
        break
      case 29:
        haze(198,19,39)
        for(let j=0;j<17;j++){
          const x=69+j*7.85,y=94-j*4.3
          points([x,y,x+32,y,x+32,y+20,x,y+20],fill(y,y+19,ink(.77),ink(.05)))
          line(x,y,x+32,y,white,1.4)
          line(x+32,y,x+32,y+25,ink(.34))
        }
        points([195,25,195,8,214,4,214,25],fire)
        line(198,25,198,11,paper)
        spark(207,15,4)
        vapour(215,72,92);vapour(98,84,47,35)
        break
      case 30:
        scatter(150,53,134,58,83,white,.7)
        haze(119,69,35)
        for(let i=0;i<120;i++){
          const t=r(),x=119+t*170,y=69-65*t-23*t*(1-t)+t*(r()-r())*40
          line(119,69,x,y,red(.28+r(.48)),.72)
        }
        for(let i=0;i<60;i++){
          const t=r(),x=119+t*134,y=69-65*t+28*t*(1-t)+t*(r()-r())*48
          line(119,69,x,y,gold(.27+r(.47)),.78)
        }
        disc(119,69,7,fire);spark(119,69,13);spark(81,32,5);spark(241,65,4)
        break
      case 31:
        for(let j=0;j<22;j++){
          const p=new Path2D()
          for(let x=-20;x<330;x++){
            const y=50+(j-10.5)*1.53+(sin(x*.085+j*.22)*31+sin(x*.035-j*.5)*9)*exp(-(((x-165)/79)**2))
            p.lineTo(x,y)
          }
          draw(p,j>7&&j<14?fire:ink(.41+.42*sin(j*.44)**2),j===10?2:.97)
        }
        break
      case 32:
        solar(181,41,29)
        for(let i=0;i<47;i++){
          const x=r(345)-19,y=26+r(62),a=-.37+r(.36)
          const c=i%4?ink(.44+r(.56)):gold(.86)
          const tilt=12+r(15)
          draw('M'+(x+tilt)+' 111Q'+(x+14)+' '+(y+32)+' '+x+' '+y,c,.8+r(.45))
          local(x,y,a,.47+r(.66),()=>{
            for(let j=0;j<7;j++)for(const s of [-1,1]){
              oval(s*1.8,-j*2.5,1,3,c,0,-s*.69)
              line(s*2,-j*2.5,s*5,-j*2.5-9,c,.65)
            }
          })
        }
        break
      case 33:
        haze(196,39,74,gold,.45)
        solar(191,36,13)
        layers(4,69)
        ridge(x=>x<147?47-.0012*(146-x)**2:45+(x-146)*3,fill(35,105,ink(.65),ink(.05)),1.5)
        ridge(x=>x>234?60-.0021*(239-x)**2:62+(234-x)*2.6,fill(46,101,ink(.88),ink(.23)),1.3)
        for(let k=0;k<68;k++){
          const x=111+r(30)
          line(x,47,x+1+r(6),92+r(13),ink(.74+r(.28)),1+r(2))
        }
        vapour(126,93,67)
        flock(210,24,.57)
        break
      case 34:
        for(let j=-3;j<=3;j++){
          const x=157+j*36,y=30+j*j*3
          const size=13.3
          disc(x,y,size,ink(.18))
          for(let k=-13;k<=13;k+=.45){
            const half=sqrt(size*size-k*k)
            const phase=.5+.5*cos(j*.997)
            const a=j<0?1:-1
            line(x+a*half,y+k,x+a*half*(1-2*phase),y+k,j===0?fire:ink(.8),1.1)
          }
        }
        layers(3,82)
        break
      case 35:
        for(let k=0;k<21;k++)oval(160,78,47+6*k,4+2.7*k,ink(.58-k*.026),.81)
        oval(160,67,47,12,grad(120,67,191,67,ink(.96),ink(.09)))
        oval(168,49,30,9,grad(135,44,201,44,ink(.96),ink(.09)))
        oval(160,32,19,7,grad(145,24,181,29,white,ink(.08)))
        disc(166,14,9,fire)
        break
      case 36: { // A low disc shines through an inversion in folded hills.
        solar(180,45,35)
        const values=[.18,.36,.62,.86,1]
        for(let j=0;j<5;j++){
          const b=40+j*13
          const edge=x=>b+8*cos(.041*x+1.61*j)+5*sin(.063*x-j*.5)+3*cos(x*.12+j)
          ridge(edge,fill(b-12,b+13,ink(values[j]),ink(values[j]*.08)),1.56,ink(values[j]*.84))
          for(let k=0;k<58;k++){
            const x=r(300),y=edge(x)+6+r(9)
            line(x,y,x+4+r(19),y,ink(values[j]*r(.36)),.85)
          }
        }
        break
      }
      case 37: { // Three folds of transparent rock suspended in a cloud bank.
        solar(171,31,24)
        for(let j=2;j>=0;j--){
          const y=j*14+46, width=64+j*10
          const left=171-width, right=171+width
          points([left,y,171,y+18,right,y,171,y-18],fill(y-16,y+17,ink(.28),ink(.88)))
          points([left,y,171,y+18,171,y+25,left,y+6],grad(left,y,171,y,ink(.43),ink(.18)))
          points([171,y+18,right,y,right,y+6,171,y+25],grad(171,y,right,y,ink(.15),ink(.41)))
          line(left,y,171,y+18,white,1.3)
          line(171,y+18,right,y,white,1.3)
        }
        for(let j=0;j<2;j++){
          const b=69+j*16
          ridge(x=>b+29*exp(-(((x-169)/(56+j*16))**2))+6*sin(.063*x+j*1.6),fill(b-6,105,ink(.42+j*.32),ink(.09)),1.3)
        }
        break
      }
      case 38: { // Alpenglow. Snow shelters in the lee of the summit.
        solar(202,39,23)
        ridge(x=>29+abs(x-136)*.5+3*sin(.22*x)+1.1*cos(.7*x),fill(30,87,ink(.95),ink(.09)),2)
        for(let k=0;k<115;k++){
          const x=130+r(58),y=28+abs(x-136)*.5+3*sin(.22*x)+r(8)
          line(x,y,x+5+r(28),y+r(35),ink(.16+r(.44)),.67+r(3))
        }
        for(let j=0;j<4;j++){
          const y=59+j*12
          const height=x=>y+10*sin(x*.023+j*2.1)+4*cos(.043*x+j)
          ridge(height,fill(y-5,y+12,ink(.32+.17*j),ink(.04)),1.2)
          for(let i=0;i<70;i++){
            const x=r(345)-15,Y=height(x)+r(11)
            line(x,Y,x+3+r(24),Y,ink(r(.29)),.67+r(.87))
          }
        }
        flock(99,25,.57)
        break
      }
      case 39: {
        haze(158,40,55,red,.89)
        pinwheel(158,40,46,73,red(.54),21)
        spark(158,40,35,fire)
        spark(158,40,14,gold(1))
        spark(184,24,6);spark(129,53,4)
        scatter(158,36,104,52,41)
        for(let j=0;j<4;j++){
          const y=49+j*14
          const edge=x=>y+21*exp(-(((x-158)/(56+j*3))**2))+6*sin(.061*x+j*1.67)
          ridge(edge,fill(y-2,y+25,ink(.46+j*.15),ink(.11)),1.92)
        }
        break
      }
      case 40: {
        solar(166,37,28)
        disc(157,31,26,paper)
        haze(166,55,19,red,.22)
        ridge(x=>59-13*sin((x-152)*.05)**2+6*cos(.072*x),fill(38,62,ink(.49),ink(.04)),1.6)
        water(56,173,23)
        ridge(x=>62+30*exp(-(((x-164)/65)**2))+9*cos(.051*x),fill(56,97,ink(.68),ink(.04)),1.72)
        ridge(x=>75+34*exp(-(((x-160)/84)**2))+6*sin(.101*x),fill(68,107,ink(.94),ink(.27)),1.68)
        break
      }
      case 41: {
        solar(177,47,39)
        for(let n=0;n<52;n++){
          const y=39+r(14),x=135+r(56)
          line(x,y,x+2+r(26),y,red(.36+r(.41)),.66+r(1.06))
        }
        ridge(x=>49+5*sin(.068*x)+6*cos(.022*x),fill(41,69,ink(.36),ink(.06)),2)
        const peak=x=>38+abs(x-169)*.46+1.7*sin(x*.14)+sin(.46*x)
        ridge(peak,fill(39,95,white,ink(.19)),1.08)
        for(let j=0;j<146;j++){
          const x=171+r(67),y=peak(x)+3+r(6)
          line(x,y,x+r(21),y+7+r(30),ink(r(.38)),1+r(3.35))
        }
        ridge(x=>83+12*sin(.041*x)+4*cos(.095*x),fill(66,96,ink(.61),ink(.04)),2.1)
        ridge(x=>93+10*cos(.049*x)+6*sin(.085*x),fill(78,118,white,ink(.19)),1.5)
        break
      }
    }
    const pixels=g.getImageData(0,0,A,H).data
    const colors=theme==='light'?['#24271e','#d94920','#9c551f']:['#f5f0df','#ed5934','#f3b462']
    canvas.width=2*w;canvas.height=2*h
    const out=canvas.getContext('2d')
    for(let j=0;j<H;j++){
      for(let i=0;i<A;i++){
        const p=4*(j*A+i), a=pixels[p],b=pixels[p+1],c=pixels[p+2]
        const fade=sat(i/A*(proof?9:compact?4.6:5.5))
        const density=(a+b+c)*pixels[p+3]*fade/65025
        if(density<screen[(i&7)+8*(j&7)])continue
        const color=a>=b&&a>=c?0:b>=c?1:2
        out.fillStyle=colors[color]
        const size=color===1 && density>.92?pitch:pitch-1
        out.fillRect((margin+i)*pitch,j*pitch,size,size)
      }
    }
  }
  window.cantripPrint={library,press}
})()
