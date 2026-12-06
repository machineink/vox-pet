// The pet on screen: one instanced mesh of voxels, a small floor and two
// lights. Renders only while the page is visible.
import * as THREE from "three";
import type { Mood, Stage } from "./rules";
import { petVoxels } from "./voxels";

export interface PetLook {
  species: string;
  stage: Stage;
  mood: Mood;
}

export class PetStage {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly camera = new THREE.PerspectiveCamera(35, 1, 0.1, 200);
  private readonly pet = new THREE.Group();
  private mesh?: THREE.InstancedMesh;
  private look?: PetLook;
  private frame = 0;
  private readonly started = performance.now();
  private readonly resize: ResizeObserver;
  private readonly onVisibility = () => this.loop();

  constructor(private readonly canvas: HTMLCanvasElement) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.camera.position.set(0, 9, 26);
    this.camera.lookAt(0, 4, 0);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x8a7f72, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(6, 14, 10);
    this.scene.add(sun);
    const floor = new THREE.Mesh(new THREE.CircleGeometry(9, 48), new THREE.MeshLambertMaterial({ color: 0xe9e1d3 }));
    floor.rotation.x = -Math.PI / 2;
    floor.position.y = -1.5;
    this.scene.add(floor, this.pet);
    this.resize = new ResizeObserver(() => this.fit());
    this.resize.observe(canvas);
    document.addEventListener("visibilitychange", this.onVisibility);
    this.fit();
    this.loop();
  }

  /** Shows a pet. Rebuilds the model only when species, stage or sleep changes. */
  show(look: PetLook): void {
    const asleep = (l?: PetLook) => l?.mood === "dormant";
    const rebuild = !this.look || this.look.species !== look.species || this.look.stage !== look.stage || asleep(this.look) !== asleep(look);
    this.look = look;
    if (!rebuild) return;
    if (this.mesh) {
      this.pet.remove(this.mesh);
      this.mesh.geometry.dispose();
      (this.mesh.material as THREE.Material).dispose();
    }
    const voxels = petVoxels(look.species, look.stage, look.mood === "dormant");
    const mesh = new THREE.InstancedMesh(new THREE.BoxGeometry(0.96, 0.96, 0.96), new THREE.MeshLambertMaterial(), voxels.length);
    const m = new THREE.Matrix4();
    const c = new THREE.Color();
    voxels.forEach((v, i) => {
      mesh.setMatrixAt(i, m.makeTranslation(v.x, v.y, v.z));
      mesh.setColorAt(i, c.setHex(v.color));
    });
    this.mesh = mesh;
    this.pet.add(mesh);
  }

  /** A short hop to acknowledge a care action. */
  react(): void {
    this.hopUntil = performance.now() + 450;
  }
  private hopUntil = 0;

  dispose(): void {
    cancelAnimationFrame(this.frame);
    this.resize.disconnect();
    document.removeEventListener("visibilitychange", this.onVisibility);
    this.mesh?.geometry.dispose();
    (this.mesh?.material as THREE.Material | undefined)?.dispose();
    this.renderer.dispose();
  }

  private fit(): void {
    const { clientWidth: w, clientHeight: h } = this.canvas;
    if (w === 0 || h === 0) return;
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
  }

  private loop(): void {
    cancelAnimationFrame(this.frame);
    if (document.hidden) return;
    this.frame = requestAnimationFrame(() => this.loop());
    this.animate((performance.now() - this.started) / 1000);
    this.renderer.render(this.scene, this.camera);
  }

  private animate(t: number): void {
    const p = this.pet;
    p.position.y = 0;
    p.rotation.set(0, 0, 0);
    p.scale.set(1, 1, 1);
    switch (this.look?.mood) {
      case "happy":
        p.position.y = Math.abs(Math.sin(t * 3.2)) * 0.8;
        p.rotation.y = Math.sin(t * 0.8) * 0.35;
        break;
      case "content":
        p.rotation.y = Math.sin(t * 0.6) * 0.25;
        p.scale.y = 1 + Math.sin(t * 2) * 0.02;
        break;
      case "sad":
        p.rotation.x = 0.18;
        p.rotation.y = Math.sin(t * 0.3) * 0.1;
        p.scale.y = 0.96;
        break;
      case "dormant":
        p.scale.y = 0.88 + Math.sin(t * 0.9) * 0.025;
        p.rotation.z = 0.08;
        break;
    }
    const hop = this.hopUntil - performance.now();
    if (hop > 0) p.position.y += Math.sin((hop / 450) * Math.PI) * 1.6;
  }
}
