import * as THREE from "/three/build/three.module.js";

const stage = document.querySelector("#stage");
const fallback = document.querySelector("#fallback");
const mode = document.querySelector("#mode");
const motion = matchMedia("(prefers-reduced-motion: reduce)");
const requested2d = new URLSearchParams(location.search).has("2d");
let teardown = () => {};

function showFallback(reason) {
  teardown();
  fallback.hidden = false;
  mode.textContent = reason;
  window.probe = { mode: "2d", reason };
}

function show3d() {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "low-power" });
  stage.append(renderer.domElement);
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(42, stage.clientWidth / stage.clientHeight, 0.1, 50);
  camera.position.set(0, 2.45, 5.3);
  camera.lookAt(0, .35, 0);
  renderer.setPixelRatio(Math.min(devicePixelRatio, 1.5));
  renderer.setSize(stage.clientWidth, stage.clientHeight, false);
  const pod = new THREE.Group();
  scene.add(pod);
  const dome = new THREE.Mesh(
    new THREE.SphereGeometry(1.05, 48, 24, 0, Math.PI * 2, 0, Math.PI / 2),
    new THREE.MeshPhongMaterial({ color: 0x35bbfd, transparent: true, opacity: .73, shininess: 70 }),
  );
  pod.add(dome);
  const base = new THREE.Mesh(new THREE.CylinderGeometry(1.13, .80, .24, 48),
    new THREE.MeshStandardMaterial({ color: 0x1465a5, emissive: 0x07274b, roughness: .4, metalness: .55 }));
  base.position.y = -.1;
  pod.add(base);
  const lower = new THREE.Mesh(new THREE.CylinderGeometry(.76, .35, .28, 32),
    new THREE.MeshStandardMaterial({ color: 0x126aab, roughness: .5 }));
  lower.position.y = -.35;
  pod.add(lower);
  for (const [radius, y] of [[1.14, -.04], [1.32, -.53], [1.64, -.62]]) {
    const ring = new THREE.Mesh(new THREE.TorusGeometry(radius, .018, 8, 64),
      new THREE.MeshBasicMaterial({ color: 0x65dafa }));
    ring.rotation.x = Math.PI / 2;
    ring.position.y = y;
    pod.add(ring);
  }
  const points = [];
  for (let i = 0; i < 260; i++) {
    points.push(Math.sin(i * 7.94) * 4.7, Math.sin(i * 3.1414) * 3.6, -2 - (i % 7) * .3);
  }
  const pointGeometry = new THREE.BufferGeometry();
  pointGeometry.setAttribute("position", new THREE.Float32BufferAttribute(points, 3));
  scene.add(new THREE.Points(pointGeometry, new THREE.PointsMaterial({ size: .022, color: 0xa6e6ff })));
  scene.add(new THREE.HemisphereLight(0xbde9ff, 0x162b62, 2.2));
  const directional = new THREE.DirectionalLight(0x9fe5ff, 2.4);
  directional.position.set(-4, 5, 3);
  scene.add(directional);
  const gl = renderer.getContext();
  const debug = gl.getExtension("WEBGL_debug_renderer_info");
  const result = {
    mode: "3d", webGl: gl.getParameter(gl.VERSION),
    renderer: debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : "unavailable",
  };
  mode.textContent = "WebGL 2";
  fallback.hidden = true;
  const samples = [];
  let previous;
  let frames = 0;
  let animationId;
  function tick(time) {
    if (previous !== undefined && frames > 15 && samples.length < 120) samples.push(time - previous);
    previous = time;
    frames++;
    pod.position.y = .3 + Math.sin(time / 650) * .13;
    renderer.render(scene, camera);
    if (samples.length === 120 && !window.probe) {
      samples.sort((a, b) => a - b);
      Object.assign(result, {
        samples: samples.length, medianMs: samples[59], p95Ms: samples[113],
        width: renderer.domElement.width, height: renderer.domElement.height,
        draws: renderer.info.render.calls, triangles: renderer.info.render.triangles,
      });
      window.probe = result;
    }
    animationId = requestAnimationFrame(tick);
  }
  animationId = requestAnimationFrame(tick);
  teardown = () => {
    cancelAnimationFrame(animationId);
    scene.traverse((object) => {
      object.geometry?.dispose();
      object.material?.dispose();
    });
    renderer.dispose();
    renderer.domElement.remove();
  };
  renderer.domElement.addEventListener("webglcontextlost", (event) => {
    event.preventDefault();
    showFallback("WebGL 上下文丢失，已切换 2D");
  }, { once: true });
  window.loseContext = () => gl.getExtension("WEBGL_lose_context")?.loseContext();
}

if (requested2d || motion.matches) {
  showFallback(requested2d ? "手动 2D 模式" : "系统减少动态效果");
} else {
  try {
    show3d();
  } catch {
    showFallback("WebGL 不可用，已切换 2D");
  }
  motion.addEventListener("change", (event) => {
    if (event.matches) showFallback("系统减少动态效果");
  });
}
