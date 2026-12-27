import Vision
import AppKit
for path in CommandLine.arguments.dropFirst() {
  print("=== \(path)")
  guard let image = NSImage(contentsOfFile: path), let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else { print("no image"); continue }
  print("screen \(cg.width)x\(cg.height)")
  let request = VNRecognizeTextRequest()
  request.recognitionLevel = .accurate
  request.recognitionLanguages = ["ru-RU", "en-US"]
  try! VNImageRequestHandler(cgImage: cg).perform([request])
  for o in request.results ?? [] {
    let b = o.boundingBox
    print(String(format: "x%.2f y%.2f h%.3f ", b.minX, 1 - b.maxY, b.height) + (o.topCandidates(1).first?.string ?? ""))
  }
}
