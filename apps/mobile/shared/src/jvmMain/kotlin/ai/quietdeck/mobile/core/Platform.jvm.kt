package ai.quietdeck.mobile.core

import java.security.MessageDigest

actual fun sha256(data: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(data)

actual fun offline(error: Throwable): Boolean = false
