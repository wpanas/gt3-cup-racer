import CoreGraphics
import CoreVideo
import Foundation
import ImageIO
import Vision

enum ToolError: Error {
    case usage
    case loadFailed(String)
    case visionFailed(String)
}

func loadCGImage(path: String) throws -> CGImage {
    let url = URL(fileURLWithPath: path)
    guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
          let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
        throw ToolError.loadFailed("Failed to load image: \(path)")
    }
    return img
}

func writeRawHeader(to data: inout Data, width: Int, height: Int) {
    var w = UInt32(width).littleEndian
    var h = UInt32(height).littleEndian
    withUnsafeBytes(of: &w) { data.append(contentsOf: $0) }
    withUnsafeBytes(of: &h) { data.append(contentsOf: $0) }
}

func decodeToRawRGBA(inPath: String, outPath: String) throws {
    let img = try loadCGImage(path: inPath)
    let w = img.width
    let h = img.height
    var rgba = Data(count: 8 + w * h * 4)
    var wLE = UInt32(w).littleEndian
    var hLE = UInt32(h).littleEndian
    rgba.replaceSubrange(0..<4, with: Data(bytes: &wLE, count: 4))
    rgba.replaceSubrange(4..<8, with: Data(bytes: &hLE, count: 4))

    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
    try rgba.withUnsafeMutableBytes { ptr in
        guard let base = ptr.baseAddress?.advanced(by: 8),
              let ctx = CGContext(
                  data: base,
                  width: w,
                  height: h,
                  bitsPerComponent: 8,
                  bytesPerRow: w * 4,
                  space: colorSpace,
                  bitmapInfo: bitmapInfo
              ) else {
            throw ToolError.loadFailed("Failed to create CGContext")
        }
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
    }
    try rgba.write(to: URL(fileURLWithPath: outPath))
}

func segmentForeground(inPath: String, outPath: String) throws {
    let img = try loadCGImage(path: inPath)
    let handler = VNImageRequestHandler(cgImage: img, options: [:])
    let request = VNGenerateForegroundInstanceMaskRequest()
    try handler.perform([request])

    guard let result = request.results?.first else {
        throw ToolError.visionFailed("No foreground instance mask returned for \(inPath)")
    }
    let maskBuffer = try result.generateScaledMaskForImage(
        forInstances: result.allInstances,
        from: handler
    )

    CVPixelBufferLockBaseAddress(maskBuffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(maskBuffer, .readOnly) }

    let mw = CVPixelBufferGetWidth(maskBuffer)
    let mh = CVPixelBufferGetHeight(maskBuffer)
    let bpr = CVPixelBufferGetBytesPerRow(maskBuffer)
    let fmt = CVPixelBufferGetPixelFormatType(maskBuffer)
    guard let base = CVPixelBufferGetBaseAddress(maskBuffer) else {
        throw ToolError.visionFailed("Null pixel buffer base address")
    }

    var out = Data(capacity: 8 + mw * mh)
    writeRawHeader(to: &out, width: mw, height: mh)

    var bytes = [UInt8](repeating: 0, count: mw * mh)
    if fmt == kCVPixelFormatType_OneComponent32Float {
        for y in 0..<mh {
            let rowPtr = base.advanced(by: y * bpr).assumingMemoryBound(to: Float32.self)
            for x in 0..<mw {
                let v = max(0.0, min(1.0, rowPtr[x]))
                bytes[y * mw + x] = UInt8((v * 255.0).rounded())
            }
        }
    } else if fmt == kCVPixelFormatType_OneComponent8 {
        for y in 0..<mh {
            let rowPtr = base.advanced(by: y * bpr).assumingMemoryBound(to: UInt8.self)
            for x in 0..<mw {
                bytes[y * mw + x] = rowPtr[x]
            }
        }
    } else {
        throw ToolError.visionFailed("Unsupported mask pixel format: \(fmt)")
    }
    out.append(contentsOf: bytes)
    try out.write(to: URL(fileURLWithPath: outPath))
}

let args = CommandLine.arguments
if args.count < 4 {
    fputs("Usage: vision_mask <decode|segment> <in> <out>\n", stderr)
    exit(2)
}

do {
    switch args[1] {
    case "decode":
        try decodeToRawRGBA(inPath: args[2], outPath: args[3])
    case "segment":
        try segmentForeground(inPath: args[2], outPath: args[3])
    default:
        throw ToolError.usage
    }
} catch {
    fputs("Error: \(error)\n", stderr)
    exit(1)
}
