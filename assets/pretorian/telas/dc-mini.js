// Renders the canvas prototype format (<x-dc> template + Component class) without the canvas runtime.
(() => {
  class DCLogic {
    constructor() { this.props = {}; this.state = {}; }
    setState(patch) { Object.assign(this.state, typeof patch === 'function' ? patch(this.state) : patch); agendar(); }
  }
  window.DCLogic = DCLogic;

  let componente, modelo, raiz, pendente = false;
  const agendar = () => { if (!pendente) { pendente = true; requestAnimationFrame(() => { pendente = false; desenhar(); }); } };

  const valor = (expr, escopo) => {
    const e = expr.trim();
    if (e === 'true') return true;
    if (e === 'false') return false;
    return e.split('.').reduce((v, k) => (v == null ? undefined : v[k]), escopo);
  };
  const interpolar = (texto, escopo) => texto.replace(/\{\{([^}]+)\}\}/g, (_, e) => { const v = valor(e, escopo); return v == null ? '' : String(v); });
  const unico = (texto) => { const m = /^\s*\{\{([^}]+)\}\}\s*$/.exec(texto); return m && m[1]; };

  const montar = (no, escopo, destino) => {
    if (no.nodeType === Node.TEXT_NODE) { destino.appendChild(document.createTextNode(interpolar(no.textContent, escopo))); return; }
    if (no.nodeType !== Node.ELEMENT_NODE) return;
    const nome = no.localName;
    if (nome === 'helmet') return;
    if (nome === 'sc-for') {
      const lista = valor(unico(no.getAttribute('list')), escopo) || [];
      const como = no.getAttribute('as');
      lista.forEach((item) => { const filho = Object.assign(Object.create(escopo), { [como]: item }); no.childNodes.forEach((n) => montar(n, filho, destino)); });
      return;
    }
    if (nome === 'sc-if') {
      if (valor(unico(no.getAttribute('value')), escopo)) no.childNodes.forEach((n) => montar(n, escopo, destino));
      return;
    }
    const el = document.createElementNS(no.namespaceURI, no.localName);
    for (const a of no.attributes) {
      if (/^on[A-Z]/.test(a.name) || /^on[a-z]+$/.test(a.name) && unico(a.value)) {
        const fn = valor(unico(a.value), escopo);
        if (typeof fn === 'function') el.addEventListener(a.name.slice(2).toLowerCase(), fn);
      } else if (!a.name.startsWith('hint-')) {
        el.setAttribute(a.name, interpolar(a.value, escopo));
      }
    }
    no.childNodes.forEach((n) => montar(n, escopo, el));
    destino.appendChild(el);
  };

  const desenhar = () => {
    const frag = document.createDocumentFragment();
    const escopo = componente.renderVals();
    modelo.childNodes.forEach((n) => montar(n, escopo, frag));
    raiz.replaceChildren(frag);
  };

  document.addEventListener('DOMContentLoaded', () => {
    const xdc = document.querySelector('x-dc');
    const helmet = xdc.querySelector('helmet');
    if (helmet) [...helmet.children].forEach((n) => document.head.appendChild(n));
    modelo = document.createElement('div');
    modelo.innerHTML = xdc.innerHTML;
    raiz = document.createElement('div');
    xdc.replaceWith(raiz);

    const fonte = document.querySelector('script[data-dc-script]');
    const Component = new Function('DCLogic', fonte.textContent + '\nreturn Component;')(DCLogic);
    componente = new Component();
    const definicoes = JSON.parse(fonte.dataset.props || '{}');
    const quadro = definicoes.$preview;
    if (quadro) Object.assign(raiz.style, { position: 'relative', width: quadro.width + 'px', height: quadro.height + 'px', overflow: 'hidden' });
    const consulta = new URLSearchParams(location.search);
    for (const [k, d] of Object.entries(definicoes)) {
      if (k.startsWith('$')) continue;
      componente.props[k] = consulta.get(k) ?? d.default;
    }
    desenhar();
    if (componente.componentDidMount) componente.componentDidMount();
  });
})();
