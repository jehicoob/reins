// Sonda con el WKWebView del sistema (el mismo motor que usa Tauri en macOS).
// Ejecuta pasos de interfaz, mide la superficie abierta y guarda una captura PNG con
// takeSnapshot (no requiere permiso de grabación de pantalla).
// Uso: swift wkprobe.swift <url> <carpeta-salida> <ancho> <alto> <tema>
import AppKit
import WebKit

let args = CommandLine.arguments
let url = URL(string: args[1])!
let outDir = args[2]
let width = Double(args[3])!
let height = Double(args[4])!
let theme = args[5]

/// Cierra lo abierto, pulsa en orden los botones cuyo texto o aria-label empieza por cada etiqueta.
func clicks(_ labels: [String]) -> String {
    let list = labels.map { String(reflecting: $0) }.joined(separator: ",")
    return """
    (async () => {
      const wait = ms => new Promise(r => setTimeout(r, ms));
      document.querySelector('dialog[open]')?.close();
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      await wait(200);
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      await wait(200);
      for (const l of [\(list)]) {
        const el = [...document.querySelectorAll('button, [role^="menuitem"], [role="option"]')]
          .find(e => (e.getAttribute('aria-label') || e.textContent).trim().startsWith(l) && e.offsetParent !== null);
        if (!el) return 'falta ' + l;
        el.click();
        await wait(350);
      }
      return 'ok';
    })()
    """
}

let nodeClick = """
(async () => {
  const wait = ms => new Promise(r => setTimeout(r, ms));
  document.querySelector('dialog[open]')?.close();
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  await wait(250);
  const n = [...document.querySelectorAll('.lz-node')].find(e => e.textContent.includes('cloudflare')) || document.querySelector('.lz-node');
  n.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, pointerId: 1 }));
  n.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, pointerId: 1 }));
  n.click();
  await wait(400);
  return 'ok';
})()
"""

let cmdK = """
(async () => {
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  await new Promise(r => setTimeout(r, 250));
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'p', metaKey: true, bubbles: true }));
  await new Promise(r => setTimeout(r, 400));
  return 'ok';
})()
"""

let menuSheets = ["Variables", "Clientes y avisos", "Adopción", "Biblioteca", "Historial", "Reglas del asistente", "Ajustes"]
var steps: [(String, String, String)] = menuSheets.map { ($0, clicks(["Más", $0]), "dialog.lz-sheet[open]") }
steps += [
    ("Inspector", nodeClick, ".lz-side"),
    ("Aplicar", clicks(["Aplicar"]), ".lz-side"),
    ("Asistente", cmdK.replacingOccurrences(of: "key: 'p'", with: "key: 'k'"), ".lz-asst"),
    ("Ir-a", cmdK, ".lz-cmd"),
]

final class Probe: NSObject, WKNavigationDelegate {
    let web: WKWebView
    let window: NSWindow
    var reloaded = false

    override init() {
        let frame = NSRect(x: 0, y: 0, width: width, height: height)
        web = WKWebView(frame: frame, configuration: WKWebViewConfiguration())
        window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
        super.init()
        window.contentView = web
        window.orderBack(nil)
        web.navigationDelegate = self
        web.load(URLRequest(url: url))
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        if !reloaded {
            reloaded = true
            web.evaluateJavaScript("localStorage.setItem('reins.theme', JSON.stringify('\(theme)')); location.reload();")
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { self.run(0) }
    }

    func run(_ i: Int) {
        if i >= steps.count { exit(0) }
        let (name, action, selector) = steps[i]
        web.callAsyncJavaScript("return await \(action)", arguments: [:], in: nil, in: .page) { result in
            let status = (try? result.get()) as? String ?? "error"
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { self.measure(i, name, selector, status) }
        }
    }

    func measure(_ i: Int, _ name: String, _ selector: String, _ status: String) {
        let js = """
        (() => {
          const d = document.querySelector(\(String(reflecting: selector)));
          if (!d) return JSON.stringify({ step: \(String(reflecting: name)), action: \(String(reflecting: status)), error: 'no está abierta' });
          const body = d.querySelector('.lz-sheet-body, .lz-pb, .lz-a-body') || d;
          const h = d.querySelector('h2');
          const a = document.activeElement;
          return JSON.stringify({ step: \(String(reflecting: name)), action: \(String(reflecting: status)), h: Math.round(d.getBoundingClientRect().height),
            bodyH: Math.round(body.getBoundingClientRect().height), bodyScrollH: body.scrollHeight,
            focus: a ? a.tagName + ' ' + getComputedStyle(a).outlineStyle : '-', vh: innerHeight });
        })()
        """
        web.evaluateJavaScript(js) { result, _ in
            print(result as? String ?? "sin resultado")
            self.web.takeSnapshot(with: WKSnapshotConfiguration()) { image, _ in
                if let image, let tiff = image.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
                   let png = rep.representation(using: .png, properties: [:]) {
                    let file = name.replacingOccurrences(of: " ", with: "-")
                    try? png.write(to: URL(fileURLWithPath: "\(outDir)/\(theme)-\(Int(width))-\(file).png"))
                }
                self.run(i + 1)
            }
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let probe = Probe()
DispatchQueue.main.asyncAfter(deadline: .now() + 90) { print("timeout"); exit(2) }
app.run()
