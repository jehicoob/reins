// Sonda WebKit con pasos configurables: ejecuta cada paso (JS asíncrono) en el WKWebView del
// sistema, imprime lo que devuelve y guarda una captura con takeSnapshot.
// Uso: swift wksteps.swift <url> <steps.json> <carpeta> <ancho> <alto> <tema>
// steps.json: [{"name": "...", "js": "cuerpo de una función async que devuelve un valor"}]
// Cada paso dispone de `wait(ms)`, `$`, `$$` y `btn(texto)`.
// La ventana está oculta: WebKit no avanza transiciones ni requestAnimationFrame en ventanas
// tapadas. Para medir o capturar estados finales, el primer paso debe desactivar las
// transiciones y simular `prefers-reduced-motion` (ver docs/PRUEBAS.md).
import AppKit
import WebKit

let a = CommandLine.arguments
let url = URL(string: a[1])!
let steps = (try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: a[2])))) as! [[String: String]]
let outDir = a[3]
let width = Double(a[4])!, height = Double(a[5])!
let theme = a[6]

final class Probe: NSObject, WKNavigationDelegate {
    let web: WKWebView
    let window: NSWindow
    var reloaded = false
    override init() {
        let frame = NSRect(x: 0, y: 0, width: width, height: height)
        // Almacén propio: dos sondas a la vez no se pisan el tema ni el resto de `localStorage`.
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: frame, configuration: config)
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
            web.evaluateJavaScript("localStorage.clear(); localStorage.setItem('reins.theme', JSON.stringify('\(theme)')); location.reload();")
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) { self.run(0) }
    }
    func run(_ i: Int) {
        if i >= steps.count { exit(0) }
        let name = steps[i]["name"]!, js = steps[i]["js"]!
        let body = "const wait = ms => new Promise(r => setTimeout(r, ms));\nconst $ = s => document.querySelector(s);\nconst $$ = s => [...document.querySelectorAll(s)];\nconst btn = t => $$('button, [role^=\"menuitem\"], [role=\"tab\"], [role=\"option\"], [role=\"treeitem\"]').find(e => (e.getAttribute('aria-label') || e.textContent).trim().startsWith(t) && e.offsetParent !== null);\n" + js
        web.callAsyncJavaScript(body, arguments: [:], in: nil, in: .page) { result in
            var text = "error"
            switch result {
            case .success(let v):
                if let d = try? JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed]) { text = String(data: d, encoding: .utf8) ?? "?" } else { text = "\(v)" }
            case .failure(let e): text = "EXCEPCIÓN: \(e)"
            }
            print("[\(name)] \(text)")
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                self.web.takeSnapshot(with: WKSnapshotConfiguration()) { image, _ in
                    if let image, let tiff = image.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
                       let png = rep.representation(using: .png, properties: [:]) {
                        try? png.write(to: URL(fileURLWithPath: "\(outDir)/\(String(format: "%02d", i))-\(name).png"))
                    }
                    self.run(i + 1)
                }
            }
        }
    }
}
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let probe = Probe()
DispatchQueue.main.asyncAfter(deadline: .now() + 240) { print("timeout"); exit(2) }
app.run()
