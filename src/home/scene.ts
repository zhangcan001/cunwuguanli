import * as THREE from "three";

export function mountScene(target: HTMLDivElement, animate: boolean, lost: () => void) {
  const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.25));
  renderer.setClearColor(0x000000, 0);
  renderer.domElement.setAttribute("aria-hidden", "true");
  target.append(renderer.domElement);
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(31, 1, .1, 45);
  camera.position.set(.13, 3.04, 7.55);
  camera.lookAt(0, .31, 0);
  scene.add(new THREE.HemisphereLight(0xd7f4ff, 0x284d53, 2.18));
  const key = new THREE.DirectionalLight(0xcfeeff, 2.91);
  key.position.set(-4, 6, 4);
  scene.add(key);

  const cabin = new THREE.Group();
  scene.add(cabin);
  const dark = new THREE.MeshStandardMaterial({ color:0x143c65, metalness:.76, roughness:.39, emissive:0x061d40 });
  const shell = new THREE.MeshStandardMaterial({ color:0x448bac, metalness:.5, roughness:.33, emissive:0x052042 });
  const cyan = new THREE.MeshBasicMaterial({ color:0x32ddff });
  const pale = new THREE.MeshBasicMaterial({ color:0x91f5ff });
  const ice = new THREE.MeshBasicMaterial({ color:0x1377c5, transparent:true, opacity:.7 });
  const glass = new THREE.ShaderMaterial({
    transparent:true, depthWrite:false, side:THREE.FrontSide,
    vertexShader:`
      varying vec3 normalView; varying vec3 eye;
      void main() {
        vec4 p=modelViewMatrix*vec4(position,1.0);
        normalView=normalize(normalMatrix*normal);
        eye=normalize(-p.xyz);
        gl_Position=projectionMatrix*p;
      }`,
    fragmentShader:`
      varying vec3 normalView; varying vec3 eye;
      void main() {
        vec3 n=normalize(normalView);
        float edge=pow(1.0-max(0.0,dot(n,normalize(eye))),3.7);
        float top=pow(max(0.0,dot(n,normalize(vec3(-0.2,0.8,0.55)))),12.0);
        float alpha=0.07+0.69*edge+0.22*top;
        gl_FragColor=vec4(mix(vec3(0.04,0.37,0.76),vec3(0.60,0.94,1.0),min(1.0,edge+top)),alpha);
      }`
  });

  function cylinder(group: THREE.Group, top: number, bottom: number, depth: number, y: number, material: THREE.Material) {
    const mesh = new THREE.Mesh(new THREE.CylinderGeometry(top, bottom, depth, 64), material);
    mesh.position.y = y;
    group.add(mesh);
    return mesh;
  }
  function ring(group: THREE.Group, r: number, thickness: number, y: number, material: THREE.Material, sweep = Math.PI * 2) {
    const mesh = new THREE.Mesh(new THREE.TorusGeometry(r, thickness, 8, 96, sweep), material);
    mesh.rotation.x = -Math.PI / 2;
    mesh.position.y = y;
    group.add(mesh);
    return mesh;
  }

  cylinder(cabin,1.88,1.81,.12,.04,shell);
  cylinder(cabin,1.81,1.47,.24,-.12,dark);
  cylinder(cabin,1.49,1.05,.17,-.31,shell);
  cylinder(cabin,.98,.46,.17,-.46,dark);
  cylinder(cabin,.38,.28,.12,-.57,cyan);
  ring(cabin,1.85,.024,.10,pale);
  ring(cabin,1.78,.036,.015,cyan);
  ring(cabin,1.63,.023,-.22,ice);
  ring(cabin,1.13,.027,-.39,cyan);
  const rimSegments=new THREE.BoxGeometry(.13,.027,.05);
  for (let i=0;i<36;i++) {
    const theta=i*Math.PI/18;
    const light=new THREE.Mesh(rimSegments,i%4===0?pale:ice);
    light.position.set(Math.sin(theta)*1.75,-.095,Math.cos(theta)*1.75);
    light.rotation.y=theta;
    cabin.add(light);
  }

  const ground = new THREE.PlaneGeometry(3.47, 3.47, 60, 60);
  ground.rotateX(-Math.PI/2);
  const grass = new THREE.Color(0x2d8469), farm = new THREE.Color(0x80a64b);
  const water = new THREE.Color(0x4abde9), wood = new THREE.Color(0x194f3c);
  const position=ground.attributes.position;
  const colors:number[]=[];
  function elevation(x:number,z:number) {
    const radius=Math.hypot(x,z);
    const uplift=Math.max(0, -.2-z)*.6;
    const edge=Math.max(0,Math.min(1,(1.72-radius)*2));
    return (.09 + .055*Math.sin(x*5+.4)*Math.cos(z*5)+uplift*(.33+.36*Math.sin(x*6)**2))*edge;
  }
  for(let i=0;i<position.count;i++) {
    const x=position.getX(i),z=position.getZ(i),radius=Math.hypot(x,z);
    if(radius>1.72)position.setXYZ(i,x/radius*1.72,0,z/radius*1.72);
    else position.setY(i,elevation(x,z));
    const river=Math.abs(x-.48*Math.sin(z*1.7)-.14);
    const fields=Math.floor((x+1.6)*6)%2!==Math.floor((z+1.6)*5)%3;
    const color=(river<.135 ? water : z<-.7 ? wood : fields?farm:grass).clone();
    color.multiplyScalar(.9+.12*Math.sin(x*19+z*13)+.05*Math.cos(z*33));
    colors.push(color.r,color.g,color.b);
  }
  ground.setAttribute("color",new THREE.Float32BufferAttribute(colors,3));
  ground.computeVertexNormals();
  const land=new THREE.Mesh(ground,new THREE.MeshStandardMaterial({vertexColors:true,roughness:.93}));
  land.position.y=.115;
  cabin.add(land);

  const walls=new THREE.MeshStandardMaterial({color:0xf9eecd,roughness:.81});
  const roof=new THREE.MeshStandardMaterial({color:0xa74535,roughness:.67});
  const houses=new THREE.Group();
  const wallGeometry=new THREE.BoxGeometry(.14,.125,.11);
  const roofGeometry=new THREE.ConeGeometry(.115,.087,4);
  for (let i=0;i<17;i++) {
    const x= -.98+(i%6)*.29, z=.19+Math.floor(i/6)*.30;
    if(Math.abs(x-.48*Math.sin(z*1.7)-.14)<.225) continue;
    const y=elevation(x,z)+.12;
    const cabinWall=new THREE.Mesh(wallGeometry,walls);
    const cabinRoof=new THREE.Mesh(roofGeometry,roof);
    cabinWall.position.set(x,y+.06,z);
    cabinRoof.position.set(x,y+.158,z);
    cabinRoof.rotation.y=Math.PI/4;
    houses.add(cabinWall,cabinRoof);
  }
  cabin.add(houses);

  const leaves=new THREE.MeshStandardMaterial({color:0x217451,roughness:1});
  const grove=new THREE.InstancedMesh(new THREE.ConeGeometry(.075,.24,7),leaves,45);
  const dummy=new THREE.Object3D();
  for(let i=0;i<45;i++) {
    const angle=i*2.39, r=.9+(i%7)*.105;
    const x=r*Math.cos(angle),z=r*Math.sin(angle);
    dummy.position.set(x,elevation(x,z)+.20,z);
    dummy.scale.setScalar(.54+(i%5)*.11);
    dummy.updateMatrix();
    grove.setMatrixAt(i,dummy.matrix);
  }
  cabin.add(grove);
  const dome=new THREE.Mesh(new THREE.SphereGeometry(1.77,64,32,0,Math.PI*2,0,Math.PI/2),glass);
  dome.scale.y=.74;
  dome.position.y=.12;
  dome.renderOrder=10;
  cabin.add(dome);

  const platform=new THREE.Group();
  scene.add(platform);
  cylinder(platform,1.34,1.25,.1,-1.16,dark);
  ring(platform,1.43,.014,-1.11,ice);
  ring(platform,1.65,.017,-1.14,ice);
  ring(platform,.77,.024,-1.08,cyan);
  const scan=ring(platform,1.68,.027,-1.135,pale,Math.PI*.61);
  ring(platform,.40,.035,-1.06,pale);
  cylinder(platform,.045,.24,.64,-.83,new THREE.MeshBasicMaterial({
    color:0x42d6ff, transparent:true, depthWrite:false, opacity:.25, blending:THREE.AdditiveBlending,
  }));

  const aura = new THREE.MeshBasicMaterial({color:0x148cff, transparent:true, depthWrite:false, opacity:.23, blending:THREE.AdditiveBlending});
  const halo = new THREE.MeshBasicMaterial({color:0x51dfff, transparent:true, depthWrite:false, opacity:.48, blending:THREE.AdditiveBlending});
  const orbitA = ring(cabin,2.03,.012,.16,halo,Math.PI*.79);
  const orbitB = ring(cabin,2.15,.011,.04,aura,Math.PI*1.56);
  ring(cabin,1.86,.070,.104,aura);
  ring(platform,2.05,.011,-1.16,aura);
  ring(platform,2.16,.012,-1.17,aura);
  ring(platform,1.68,.083,-1.153,aura,Math.PI*.72);
  const majorTicks=new THREE.InstancedMesh(rimSegments,halo,8);
  const minorTicks=new THREE.InstancedMesh(rimSegments,aura,40);
  let largeTick=0, smallTick=0;
  for(let i=0;i<48;i++){
    const angle=i*Math.PI/24;
    const large=i%6===0;
    dummy.position.set(Math.sin(angle)*1.99,-1.155,Math.cos(angle)*1.99);
    dummy.rotation.y=angle;
    dummy.scale.set(large?.97:.50,.46,.74);
    dummy.updateMatrix();
    if(large)majorTicks.setMatrixAt(largeTick++,dummy.matrix);
    else minorTicks.setMatrixAt(smallTick++,dummy.matrix);
  }
  platform.add(majorTicks,minorTicks);
  const beamGlow=new THREE.Mesh(new THREE.CylinderGeometry(.13,.41,.69,32),aura);
  beamGlow.position.y=-.83;
  platform.add(beamGlow);

  const stars=Array.from({ length: 330 },(_,i)=>[
    Math.sin(i*81.75)*8.5, Math.cos(i*25.39)*4, -2.7-(i%10)*.45,
  ]).flat();
  const starsGeometry=new THREE.BufferGeometry();
  starsGeometry.setAttribute("position",new THREE.Float32BufferAttribute(stars,3));
  scene.add(new THREE.Points(starsGeometry,new THREE.PointsMaterial({color:0x8bcfff,size:.020,transparent:true,opacity:.8})));

  let frame=0, last=-Infinity, stopped=false;
  function paint(time:number) {
    cabin.position.y=.04+(animate?Math.sin(time/1400)*.09:0);
    cabin.rotation.y=(animate?Math.sin(time/4500)*.17:0);
    scan.rotation.z=time/2900;
    orbitA.rotation.z=.87+time/5200;
    orbitB.rotation.z=3.12-time/6900;
    renderer.render(scene,camera);
  }
  function resize() {
    const width=target.clientWidth,height=target.clientHeight;
    if(!width||!height||stopped)return;
    camera.aspect=width/height;
    camera.zoom=Math.max(.88,Math.min(1.17,camera.aspect*.59));
    camera.updateProjectionMatrix();
    renderer.setSize(width,height,false);
    paint(Number.isFinite(last)?last:0);
  }
  const observer=new ResizeObserver(resize);
  observer.observe(target);
  function tick(time:number) {
    if(stopped||document.hidden)return;
    if(time-last>=30) {
      paint(time);
      last=time;
    }
    frame=requestAnimationFrame(tick);
  }
  function visibility() {
    cancelAnimationFrame(frame);
    if(animate&&!document.hidden&&!stopped)frame=requestAnimationFrame(tick);
  }
  const onLost=(event:Event)=>{
    event.preventDefault();
    lost();
  };
  renderer.domElement.addEventListener("webglcontextlost",onLost,{once:true});
  document.addEventListener("visibilitychange",visibility);
  resize();
  visibility();
  return ()=>{
    stopped=true;
    cancelAnimationFrame(frame);
    observer.disconnect();
    document.removeEventListener("visibilitychange",visibility);
    renderer.domElement.removeEventListener("webglcontextlost",onLost);
    const geometries=new Set<THREE.BufferGeometry>(), materials=new Set<THREE.Material>();
    scene.traverse(object=>{
      if(object instanceof THREE.Mesh || object instanceof THREE.Points){
        geometries.add(object.geometry);
        for(const material of [object.material].flat())materials.add(material);
      }
    });
    geometries.forEach(item=>item.dispose());
    materials.forEach(item=>item.dispose());
    renderer.dispose();
    renderer.forceContextLoss();
    renderer.domElement.remove();
  };
}
