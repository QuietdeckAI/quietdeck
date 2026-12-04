package ai.quietdeck.mobile.core

import java.security.MessageDigest

actual fun sha256(data: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(data)

// Android has no local network prompt: a request that fails offline really is offline.
actual fun offline(error: Throwable): Boolean = false
