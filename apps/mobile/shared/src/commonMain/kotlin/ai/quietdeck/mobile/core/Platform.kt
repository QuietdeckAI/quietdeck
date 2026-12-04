package ai.quietdeck.mobile.core

/** SHA-256, from the platform (CommonCrypto on iOS, MessageDigest elsewhere): PKCE's challenge. Adapted from Fleetlayer's app. */
expect fun sha256(data: ByteArray): ByteArray

/**
 * Whether a request failed because the phone says it isn't online. On iOS that's also how a request to a deck on the
 * local network fails until the person has answered whether the app may reach it (Local Network privacy), so sign-in
 * waits through it ([patiently]). Adapted from Fleetlayer's app.
 */
expect fun offline(error: Throwable): Boolean
