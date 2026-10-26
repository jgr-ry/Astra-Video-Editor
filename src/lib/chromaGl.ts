// Clave de color (croma) y LUT 3D en la vista previa con WebGL. El sombreador
// aplica la misma fórmula que `ChromaParams::apply` (timeline/style.rs) y
// `applyChroma` (look.ts), y la misma interpolación trilineal que `Lut3d::sample`
// (render/lut.rs) sobre la misma tabla de 8 bits, en el mismo orden que la
// exportación: clave → LUT (el color y el desenfoque, después, con CSS).

import type { ChromaParams } from "./look";
import type { LutTable } from "./types";

/** LUT preparada para la textura: las rebanadas de azul en una cuadrícula. */
export interface GpuLut {
  /** Identifica la tabla (para no volver a subirla). */
  key: string;
  size: number;
  cols: number;
  rows: number;
  domainMin: [number, number, number];
  domainMax: [number, number, number];
  /** RGBA de (cols·size) × (rows·size). */
  rgba: Uint8Array;
}

/** Coloca las rebanadas de azul de la tabla en una cuadrícula (la textura no
 *  puede ser de 65·65 = 4225 de ancho en todos los equipos). */
export function gpuLut(key: string, t: LutTable): GpuLut {
  const n = t.size;
  const cols = Math.ceil(Math.sqrt(n));
  const rows = Math.ceil(n / cols);
  const w = cols * n;
  const rgba = new Uint8Array(w * rows * n * 4);
  for (let b = 0; b < n; b++) {
    const ox = (b % cols) * n;
    const oy = Math.floor(b / cols) * n;
    for (let g = 0; g < n; g++) {
      for (let r = 0; r < n; r++) {
        const src = ((b * n + g) * n + r) * 3;
        const dst = ((oy + g) * w + ox + r) * 4;
        rgba[dst] = t.rgb[src]!;
        rgba[dst + 1] = t.rgb[src + 1]!;
        rgba[dst + 2] = t.rgb[src + 2]!;
        rgba[dst + 3] = 255;
      }
    }
  }
  return { key, size: n, cols, rows, domainMin: t.domainMin, domainMax: t.domainMax, rgba };
}

/** Lo que dibuja el lienzo: clave de color, LUT o las dos. */
export interface GlLook {
  chroma: ChromaParams | null;
  lut: { table: GpuLut; intensity: number } | null;
}

const VERT = `
attribute vec2 p;
varying vec2 uv;
void main() {
  uv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
  gl_Position = vec4(p, 0.0, 1.0);
}`;

const FRAG = `
precision highp float;
uniform sampler2D tex;
uniform bool keyOn;
uniform vec3 w;
uniform vec3 u;
uniform float lo;
uniform float soft;
uniform float spill;
uniform bool lutOn;
uniform sampler2D lut;
uniform float n;
uniform float cols;
uniform float rows;
uniform vec3 dmin;
uniform vec3 dmax;
uniform float k;
varying vec2 uv;

// Centro de la celda (r, g) de la rebanada de azul b en la cuadrícula.
vec2 cell(float b, vec2 rg) {
  // (Con enteros en coma flotante: el +0,5 evita que 3/3 dé 0,999… y caiga en la fila anterior.)
  float row = floor((b + 0.5) / cols);
  float col = b - row * cols;
  return vec2((col * n + rg.x + 0.5) / (cols * n), (row * n + rg.y + 0.5) / (rows * n));
}

vec3 applyLut(vec3 c) {
  vec3 t = clamp((c - dmin) / (dmax - dmin), 0.0, 1.0) * (n - 1.0);
  float bi = min(floor(t.b), n - 2.0);
  // El filtro lineal de la textura interpola rojo y verde; el azul, entre rebanadas.
  vec3 a = texture2D(lut, cell(bi, t.rg)).rgb;
  vec3 b = texture2D(lut, cell(bi + 1.0, t.rg)).rgb;
  return mix(a, b, t.b - bi);
}

void main() {
  vec4 c = texture2D(tex, uv);
  // La textura llega sin premultiplicar (UNPACK_PREMULTIPLY_ALPHA = false).
  float a = c.a;
  vec3 rgb = c.rgb;
  if (keyOn) {
    float score = dot(w, c.rgb);
    a = clamp((lo - score) / soft, 0.0, 1.0) * c.a;
    rgb = clamp(c.rgb - spill * max(score, 0.0) * u, 0.0, 1.0);
  }
  if (lutOn) rgb = mix(rgb, applyLut(rgb), k);
  // El lienzo compone en premultiplicado.
  gl_FragColor = vec4(rgb * a, a);
}`;

export class ChromaRenderer {
  private gl: WebGLRenderingContext;
  private prog: WebGLProgram;
  private tex: WebGLTexture;
  private lutTex: WebGLTexture;
  private lutKey: string | null = null;
  private loc: Record<string, WebGLUniformLocation | null>;

  /** Lanza un error si el equipo no tiene WebGL. */
  constructor(readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", { premultipliedAlpha: true, alpha: true, antialias: false, preserveDrawingBuffer: false });
    if (!gl) throw new Error("WebGL no está disponible");
    this.gl = gl;
    const shader = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "sombreador");
      return s;
    };
    const prog = gl.createProgram()!;
    gl.attachShader(prog, shader(gl.VERTEX_SHADER, VERT));
    gl.attachShader(prog, shader(gl.FRAGMENT_SHADER, FRAG));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog) ?? "programa");
    this.prog = prog;
    gl.useProgram(prog);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const p = gl.getAttribLocation(prog, "p");
    gl.enableVertexAttribArray(p);
    gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0);
    this.tex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    this.lutTex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.lutTex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const names = ["tex", "keyOn", "w", "u", "lo", "soft", "spill", "lutOn", "lut", "n", "cols", "rows", "dmin", "dmax", "k"];
    this.loc = Object.fromEntries(names.map((nm) => [nm, gl.getUniformLocation(prog, nm)]));
    gl.uniform1i(this.loc.tex!, 0);
    gl.uniform1i(this.loc.lut!, 1);
  }

  /** Dibuja `source` con la clave y la LUT. Devuelve `false` si aún no hay imagen que dibujar. */
  render(source: HTMLVideoElement | HTMLImageElement, look: GlLook): boolean {
    const gl = this.gl;
    if (source instanceof HTMLVideoElement && source.readyState < 2) return false;
    if (source instanceof HTMLImageElement && !source.complete) return false;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.useProgram(this.prog);
    const lut = look.lut;
    if (lut && this.lutKey !== lut.table.key) {
      const t = lut.table;
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.lutTex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, t.cols * t.size, t.rows * t.size, 0, gl.RGBA, gl.UNSIGNED_BYTE, t.rgba);
      this.lutKey = t.key;
    }
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.tex);
    try {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
    } catch {
      return false;
    }
    const k = look.chroma;
    gl.uniform1i(this.loc.keyOn!, k ? 1 : 0);
    if (k) {
      gl.uniform3fv(this.loc.w!, k.w);
      gl.uniform3fv(this.loc.u!, k.u);
      gl.uniform1f(this.loc.lo!, k.lo);
      gl.uniform1f(this.loc.soft!, k.soft);
      gl.uniform1f(this.loc.spill!, k.spill);
    }
    gl.uniform1i(this.loc.lutOn!, lut ? 1 : 0);
    if (lut) {
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.lutTex);
      gl.activeTexture(gl.TEXTURE0);
      gl.uniform1f(this.loc.n!, lut.table.size);
      gl.uniform1f(this.loc.cols!, lut.table.cols);
      gl.uniform1f(this.loc.rows!, lut.table.rows);
      gl.uniform3fv(this.loc.dmin!, lut.table.domainMin);
      gl.uniform3fv(this.loc.dmax!, lut.table.domainMax);
      gl.uniform1f(this.loc.k!, Math.max(0, Math.min(1, lut.intensity)));
    }
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    return true;
  }

  dispose() {
    this.gl.deleteTexture(this.tex);
    this.gl.deleteTexture(this.lutTex);
    this.gl.deleteProgram(this.prog);
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
