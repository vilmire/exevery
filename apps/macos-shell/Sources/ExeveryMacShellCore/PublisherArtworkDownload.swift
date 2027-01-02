import Foundation

/// A bounded, credential-free request for an image named by a trusted recipe.
final class PublisherArtworkDownload: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    private let finished = DispatchSemaphore(value: 0)
    private var body = Data()
    private var succeeded = false
    private let limit = ShellHTTPBridge.artworkMaximumBytes

    static func image(_ rule: LibraryRules.PublisherArtwork) -> Data? {
        guard PictureCache.isName(rule.sha256), let source = URLComponents(string: rule.url),
              source.scheme == "https", source.host?.isEmpty == false,
              source.user == nil, source.password == nil, source.port == nil,
              source.query == nil, source.fragment == nil, let url = source.url else { return nil }
        let download = PublisherArtworkDownload()
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        config.urlCache = nil
        config.timeoutIntervalForRequest = 5
        config.timeoutIntervalForResource = 8
        let session = URLSession(configuration: config, delegate: download, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        var request = URLRequest(url: url)
        request.httpShouldHandleCookies = false
        request.setValue("image/jpeg,image/png,image/webp", forHTTPHeaderField: "Accept")
        session.dataTask(with: request).resume()
        guard download.finished.wait(timeout: .now() + 9) == .success, download.succeeded,
              PictureCache.type(of: download.body) != nil,
              PictureCache.hash(download.body) == rule.sha256 else { return nil }
        return download.body
    }

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
                    completionHandler: @escaping @Sendable (URLSession.ResponseDisposition) -> Void) {
        let type = response.mimeType ?? ""
        let accepted = (response as? HTTPURLResponse)?.statusCode == 200 &&
            ["image/jpeg", "image/png", "image/webp"].contains(type) &&
            response.expectedContentLength <= Int64(limit)
        completionHandler(accepted ? .allow : .cancel)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        guard data.count <= limit - body.count else {
            dataTask.cancel()
            return
        }
        body.append(data)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        succeeded = error == nil
        finished.signal()
    }
}
