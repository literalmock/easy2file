// PDF helper built on macOS PDFKit, run with `osascript -l JavaScript`.
// Needs nothing installed: PDFKit ships with every Mac.
//
//   pdf.js text   <in.pdf> <out.txt>
//   pdf.js pages  <in.pdf> <out-dir> <stem> <png|jpg> <dpi> <jpeg-quality 0-1>
ObjC.import("Foundation");
ObjC.import("AppKit");
ObjC.import("PDFKit");

function fail(msg) {
  $.NSFileHandle.fileHandleWithStandardError.writeData(
    $(msg + "\n").dataUsingEncoding($.NSUTF8StringEncoding),
  );
  $.exit(1);
}

function run(argv) {
  const [mode, input, output] = argv;
  const doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(input));
  if (!doc || doc.isNil()) fail("This PDF could not be opened.");
  if (doc.isLocked) fail("This PDF is password-protected.");

  if (mode === "text") {
    const text = doc.string;
    const s = text && !text.isNil() ? text : $("");
    if (!s.writeToFileAtomicallyEncodingError($(output), true, $.NSUTF8StringEncoding, null)) {
      fail("Couldn't write the text file.");
    }
    return "";
  }

  if (mode === "pages") {
    const stem = argv[3];
    const fmt = argv[4] === "jpg" ? $.NSBitmapImageFileTypeJPEG : $.NSBitmapImageFileTypePNG;
    const scale = Number(argv[5]) / 72; // PDF points are 1/72 inch
    const quality = Number(argv[6]);
    const count = doc.pageCount;
    const digits = String(count).length;
    for (let i = 0; i < count; i++) {
      const page = doc.pageAtIndex(i);
      const box = page.boundsForBox($.kPDFDisplayBoxMediaBox);
      const w = Math.max(1, Math.round(box.size.width * scale));
      const h = Math.max(1, Math.round(box.size.height * scale));
      const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
        null, w, h, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0,
      );
      $.NSGraphicsContext.saveGraphicsState;
      const ctx = $.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep);
      $.NSGraphicsContext.currentContext = ctx;
      $.NSColor.whiteColor.setFill;
      $.NSRectFill($.NSMakeRect(0, 0, w, h));
      const cg = ctx.CGContext;
      $.CGContextScaleCTM(cg, scale, scale);
      page.drawWithBoxToContext($.kPDFDisplayBoxMediaBox, cg);
      $.NSGraphicsContext.restoreGraphicsState;

      const props = $.NSMutableDictionary.alloc.init;
      if (argv[4] === "jpg") props.setObjectForKey($(quality), $.NSImageCompressionFactor);
      const data = rep.representationUsingTypeProperties(fmt, props);
      const name = `${stem}-${String(i + 1).padStart(digits, "0")}.${argv[4]}`;
      if (!data.writeToFileAtomically($(output + "/" + name), true)) fail("Couldn't write page " + (i + 1) + ".");
    }
    return "";
  }

  fail("Unknown mode: " + mode);
}
