package ai.quietdeck.mobile.core

import io.ktor.client.engine.darwin.DarwinHttpRequestException
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.UByteVar
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.usePinned
import platform.CoreCrypto.CC_SHA256
import platform.CoreCrypto.CC_SHA256_DIGEST_LENGTH
import platform.Foundation.NSURLErrorDomain
import platform.Foundation.NSURLErrorNotConnectedToInternet

// Both adapted from Fleetlayer's app (apps/mobile, Apache 2.0).

@OptIn(ExperimentalForeignApi::class)
actual fun sha256(data: ByteArray): ByteArray {
    val digest = ByteArray(CC_SHA256_DIGEST_LENGTH)
    digest.usePinned { out ->
        if (data.isEmpty()) {
            CC_SHA256(null, 0u, out.addressOf(0).reinterpret<UByteVar>())
        } else {
            data.usePinned { input -> CC_SHA256(input.addressOf(0), data.size.convert(), out.addressOf(0).reinterpret<UByteVar>()) }
        }
    }
    return digest
}

actual fun offline(error: Throwable): Boolean {
    var cause: Throwable? = error
    while (cause != null) {
        if (cause is DarwinHttpRequestException) {
            val origin = cause.origin
            return origin.domain == NSURLErrorDomain && origin.code == NSURLErrorNotConnectedToInternet
        }
        cause = cause.cause
    }
    return false
}
