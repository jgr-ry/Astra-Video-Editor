// Clave de color (croma) en la vista previa con WebGL. El sombreador aplica la
// misma fórmula que `ChromaParams::apply` (timeline/style.rs) y `applyChroma`
// (look.ts), sobre los valores sRGB tal cual, como la exportación.

import type { ChromaParams } from "./look";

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
uniform vec3 w;
uniform vec3 u;
uniform float lo;
uniform float soft;
uniform float spill;
varying vec2 uv;
void main() {
  vec4 c = texture2D(tex, uv);
  // La textura llega sin premultiplicar (UNPACK_PREMULTIPLY_ALPHA = false).
  float score = dot(w, c.rgb);
  float a = clamp((lo - score) / soft, 0.0, 1.0) * c.a;
  vec3 rgb = clamp(c.rgb - spill * max(score, 0.0) * u, 0.0, 1.0);
  // El lienzo compone en premultiplicado.
  gl_FragColor = vec4(rgb * a, a);
}`;

export class ChromaRenderer {
  private gl: WebGLRenderingContext;
  private prog: WebGLProgram;
  private tex: WebGLTexture;
  private loc: Record<"w" | "u" | "lo" | "soft" | "spill", WebGLUniformLocation | null>;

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
    this.loc = {
      w: gl.getUniformLocation(prog, "w"),
      u: gl.getUniformLocation(prog, "u"),
      lo: gl.getUniformLocation(prog, "lo"),
      soft: gl.getUniformLocation(prog, "soft"),
      spill: gl.getUniformLocation(prog, "spill"),
    };
  }

  /** Dibuja `source` con la clave. Devuelve `false` si aún no hay imagen que dibujar. */
  render(source: HTMLVideoElement | HTMLImageElement, k: ChromaParams): boolean {
    const gl = this.gl;
    if (source instanceof HTMLVideoElement && source.readyState < 2) return false;
    if (source instanceof HTMLImageElement && !source.complete) return false;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.useProgram(this.prog);
    gl.bindTexture(gl.TEXTURE_2D, this.tex);
    try {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
    } catch {
      return false;
    }
    gl.uniform3fv(this.loc.w, k.w);
    gl.uniform3fv(this.loc.u, k.u);
    gl.uniform1f(this.loc.lo, k.lo);
    gl.uniform1f(this.loc.soft, k.soft);
    gl.uniform1f(this.loc.spill, k.spill);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    return true;
  }

  dispose() {
    this.gl.deleteTexture(this.tex);
    this.gl.deleteProgram(this.prog);
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
