// ferrotwin-photos on iOS: UIImagePickerController with its square editing (expo-image-picker's
// allowsEditing), from the library or the camera; the square crop as a JPEG at quality 0.8,
// scaled down to max_side and written off the main thread.

import UIKit

// Every pick is answered exactly once, however the picker ends: Rust shows one picker at a time,
// and a lost answer would leave every later pick answered Cancelled.
final class TwinPhotos: NSObject, PhotosPlatform, UIImagePickerControllerDelegate, UINavigationControllerDelegate,
    UIAdaptivePresentationControllerDelegate, @unchecked Sendable
{
    private static let shared = TwinPhotos()
    /// The pick that's showing's longest side.
    private var maxSide: UInt32?

    static func install() {
        installPhotosPlatform(platform: shared)
    }

    func pick(source: Source, options: PickOptions) {
        DispatchQueue.main.async {
            self.maxSide = options.maxSide
            let picker = UIImagePickerController()
            let type: UIImagePickerController.SourceType = source == .camera ? .camera : .photoLibrary
            // No camera (the simulator): the library instead.
            picker.sourceType = UIImagePickerController.isSourceTypeAvailable(type) ? type : .photoLibrary
            picker.allowsEditing = true
            picker.delegate = self
            let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            var top = scenes.flatMap(\.windows).first(where: \.isKeyWindow)?.rootViewController
            while let presented = top?.presentedViewController { top = presented }
            guard let top else { return photosPicked(photo: .failed) }
            picker.presentationController?.delegate = self
            // UIKit refuses to present from a controller that's going away or off screen, with only a
            // log line and no delegate call. (presentedViewController isn't set at once for a picker
            // that runs out of process, so it can't tell afterwards.)
            guard !top.isBeingDismissed, top.viewIfLoaded?.window != nil else { return photosPicked(photo: .failed) }
            top.present(picker, animated: true)
        }
    }

    /// Swiped away: UIImagePickerController doesn't call imagePickerControllerDidCancel then.
    func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
        photosPicked(photo: .cancelled)
    }

    func imagePickerController(
        _ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
    ) {
        picker.dismiss(animated: true)
        let edited = info[.editedImage] as? UIImage
        let originalImage = info[.originalImage] as? UIImage
        guard let original = originalImage ?? edited else { return photosPicked(photo: .failed) }
        // In the original's pixels: no use on the edited image.
        let cropRect = originalImage == nil ? nil : (info[.cropRect] as? NSValue)?.cgRectValue
        // 0 is no cap, not an empty picture.
        let maxSide = maxSide.flatMap { $0 > 0 ? $0 : nil }
        // Cropping, scaling and encoding a camera's full-size photo takes a while: not on the main thread.
        DispatchQueue.global(qos: .userInitiated).async {
            let file = FileManager.default.temporaryDirectory
                .appendingPathComponent("ferrotwin_photo_\(Int(Date().timeIntervalSince1970 * 1000)).jpg")
            let square = Self.square(edited: edited, original: original, cropRect: cropRect, maxSide: maxSide)
            guard let data = Self.scaled(square, to: maxSide).jpegData(compressionQuality: 0.8),
                  (try? data.write(to: file)) != nil
            else {
                return photosPicked(photo: .failed)
            }
            photosPicked(photo: .picked(path: file.path))
        }
    }

    /// The square the person chose. The edited image when it is one; iOS 26.5's simulator (at
    /// least) gives the whole photo there, so then the original cut to the crop rectangle the editor
    /// reports, made square, or with no usable rectangle the photo's centre square: drawn once, at
    /// most `maxSide` a side.
    private static func square(edited: UIImage?, original: UIImage, cropRect: CGRect?, maxSide: UInt32?) -> UIImage {
        func pixels(_ image: UIImage) -> CGSize {
            CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        }
        if let edited {
            let size = pixels(edited)
            if min(size.width, size.height) >= 2, abs(size.width - size.height) <= 1 { return edited }
        }
        // Pixels of the upright photo, as cropRect is.
        let whole = CGRect(origin: .zero, size: pixels(original))
        var rect = cropRect.map { $0.intersection(whole) } ?? .null
        if rect.isNull || !(rect.minX.isFinite && rect.minY.isFinite && rect.width >= 1 && rect.height >= 1) { rect = whole }
        let side = min(rect.width, rect.height).rounded(.down)
        guard side >= 1 else { return original }
        rect = CGRect(x: (rect.midX - side / 2).rounded(), y: (rect.midY - side / 2).rounded(), width: side, height: side)
        let out = maxSide.map { min(side, CGFloat($0)) } ?? side
        let k = out / side
        let format = UIGraphicsImageRendererFormat.default()
        format.scale = 1
        format.opaque = true
        // draw(in:) turns the photo upright; the offset leaves only the square in the canvas.
        return UIGraphicsImageRenderer(size: CGSize(width: out, height: out), format: format).image { _ in
            original.draw(in: CGRect(x: -rect.minX * k, y: -rect.minY * k, width: whole.width * k, height: whole.height * k))
        }
    }

    /// The image at most `maxSide` pixels on its longest side (pixels, not points: drawn at scale 1).
    private static func scaled(_ image: UIImage, to maxSide: UInt32?) -> UIImage {
        let pixels = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        guard let maxSide, max(pixels.width, pixels.height) > CGFloat(maxSide) else { return image }
        let ratio = CGFloat(maxSide) / max(pixels.width, pixels.height)
        let size = CGSize(width: (pixels.width * ratio).rounded(), height: (pixels.height * ratio).rounded())
        let format = UIGraphicsImageRendererFormat.default()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: size, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: size)) }
    }

    func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
        picker.dismiss(animated: true)
        photosPicked(photo: .cancelled)
    }
}
