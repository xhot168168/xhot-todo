import CoreText; import Foundation
// 每行：键\t字体\t字号\t字距\t文字 → 键\t宽\t每个字的 x\t每个字的 path（y 向下，基线为 0）
while let line = readLine() {
  let f = line.components(separatedBy: "\t"); let size = Double(f[2])!, track = Double(f[3])!
  let font = f[1].hasPrefix(".") ? CTFontCreateUIFontForLanguage(f[1] == ".bold" ? .emphasizedSystem : .system, size, "zh-Hans" as CFString)! : CTFontCreateWithName(f[1] as CFString, size, nil)
  let s = NSAttributedString(string: f[4], attributes: [NSAttributedString.Key(kCTFontAttributeName as String): font, NSAttributedString.Key(kCTKernAttributeName as String): track])
  let ct = CTLineCreateWithAttributedString(s); var xs = [String](), ps = [String]()
  for run in CTLineGetGlyphRuns(ct) as! [CTRun] {
    let n = CTRunGetGlyphCount(run); var g = [CGGlyph](repeating: 0, count: n), p = [CGPoint](repeating: .zero, count: n)
    CTRunGetGlyphs(run, CFRange(), &g); CTRunGetPositions(run, CFRange(), &p)
    let rf = (CTRunGetAttributes(run) as NSDictionary)[kCTFontAttributeName as String] as! CTFont
    for i in 0..<n { var d = ""; let r = { (v: CGFloat) in String(format: "%g", (Double(v) * 10).rounded() / 10) }
      if let path = CTFontCreatePathForGlyph(rf, g[i], nil) { path.applyWithBlock { e in let q = e.pointee.points
        let c = { (k: Int) in "\(r(q[k].x)) \(r(-q[k].y))" }
        switch e.pointee.type { case .moveToPoint: d += "M" + c(0); case .addLineToPoint: d += "L" + c(0); case .addQuadCurveToPoint: d += "Q" + c(0) + " " + c(1); case .addCurveToPoint: d += "C" + c(0) + " " + c(1) + " " + c(2); default: d += "Z" } } }
      if !d.isEmpty { xs.append(r(p[i].x)); ps.append(d) } } }
  print(f[0], CTLineGetTypographicBounds(ct, nil, nil, nil), xs.joined(separator: ","), ps.joined(separator: "|"), separator: "\t")
}
