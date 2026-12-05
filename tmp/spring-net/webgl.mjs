// Raw WebGL2 adapter. Persistent buffers keyed by draw group; no framework.
export class Drawing {
  constructor(canvas) {
    this.canvas = canvas;
    const gl = canvas.getContext('webgl2', {antialias: true, alpha: true, premultipliedAlpha: true});
    if (!gl) throw new Error('WebGL2 unavailable');
    this.gl = gl;
    this.buffers = new Map();
    const shader = (type, source) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, source);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
    const vertex = `#version 300 es
      layout(location=0) in vec4 segment;
      uniform float width;
      uniform bool circle;
      out vec2 local;
      flat out float lengthPx;
      void main() {
        vec2 corners[6] = vec2[6](vec2(0,-1),vec2(1,-1),vec2(0,1),vec2(0,1),vec2(1,-1),vec2(1,1));
        vec2 c = corners[gl_VertexID];
        vec2 delta = segment.zw - segment.xy;
        lengthPx = length(delta);
        vec2 tangent = lengthPx > 0.00001 ? delta / lengthPx : vec2(1,0);
        vec2 normal = vec2(-tangent.y,tangent.x);
        vec2 p;
        if (circle) {
          local = vec2(2.*c.x-1.,c.y)*(width*.5+1.);
          p = segment.xy+local;
        } else {
          local = vec2(c.x*lengthPx,c.y*(width*.5+1.));
          p = segment.xy+tangent*local.x+normal*local.y;
        }
        gl_Position = vec4(2.*p.x/1440.-1.,1.-2.*p.y/900.,0,1);
      }`;
    const fragment = `#version 300 es
      precision highp float;
      uniform vec3 color;
      uniform float width;
      uniform bool circle;
      uniform bool clipPlot;
      uniform vec2 resolution;
      in vec2 local;
      flat in float lengthPx;
      out vec4 outColor;
      void main() {
        vec2 p = vec2(gl_FragCoord.x/resolution.x*1440.,(1.-gl_FragCoord.y/resolution.y)*900.);
        if (clipPlot && (p.x<900. || p.x>1320. || p.y<320. || p.y>555.)) discard;
        float d = circle ? length(local) : abs(local.y);
        float a = 1.-smoothstep(width*.5-.5,width*.5+.5,d);
        outColor = vec4(color*a,a);
      }`;
    this.program = gl.createProgram();
    gl.attachShader(this.program, shader(gl.VERTEX_SHADER, vertex));
    gl.attachShader(this.program, shader(gl.FRAGMENT_SHADER, fragment));
    gl.linkProgram(this.program);
    if (!gl.getProgramParameter(this.program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(this.program));
    this.uniform = {};
    for (const name of ['color', 'width', 'circle', 'clipPlot', 'resolution']) this.uniform[name] = gl.getUniformLocation(this.program, name);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(this.program);
  }
  begin() {
    const gl = this.gl;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(this.uniform.resolution, this.canvas.width, this.canvas.height);
  }
  draw(key, data, width, color, circle = false, clip = false) {
    const gl = this.gl;
    let resource = this.buffers.get(key);
    if (!resource) {
      resource = {buffer: gl.createBuffer(), capacity: 0};
      this.buffers.set(key, resource);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, resource.buffer);
    if (resource.capacity < data.byteLength) {
      resource.capacity = Math.max(64, data.byteLength * 2);
      gl.bufferData(gl.ARRAY_BUFFER, resource.capacity, gl.DYNAMIC_DRAW);
    }
    if (data.byteLength) gl.bufferSubData(gl.ARRAY_BUFFER, 0, data);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 16, 0);
    gl.vertexAttribDivisor(0, 1);
    gl.uniform3f(this.uniform.color, ...color.map(v => v / 255));
    gl.uniform1f(this.uniform.width, width);
    gl.uniform1i(this.uniform.circle, circle);
    gl.uniform1i(this.uniform.clipPlot, clip);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, data.length / 4);
  }
}
