package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.ApproveAll
import ai.quietdeck.mobile.core.ApproveReport
import ai.quietdeck.mobile.core.DeckJson
import ai.quietdeck.mobile.core.ReportAnswerAdd
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * What the deck last showed, kept on the phone so a tab opens at once (and with no connection) while a fresh copy
 * comes: the documents, each report, the board and the sessions, one file each, with the deck they came from. A file
 * from another deck, or one that no longer reads (an older app's shape), is taken as nothing kept.
 */
class Cache(private val folder: Folder, private val deck: String) {
    fun <T> read(name: String, serializer: KSerializer<T>): T? {
        val text = folder.read(file(name))?.decodeToString() ?: return null
        return runCatching {
            val kept = DeckJson.parseToJsonElement(text).jsonObject
            if (kept["deck"]?.jsonPrimitive?.content != deck) return null
            DeckJson.decodeFromJsonElement(serializer, kept.getValue("value"))
        }.getOrNull()
    }

    fun <T> write(name: String, serializer: KSerializer<T>, value: T) {
        val kept = buildJsonObject {
            put("deck", JsonPrimitive(deck))
            put("value", DeckJson.encodeToJsonElement(serializer, value))
        }
        folder.write(file(name), kept.toString().encodeToByteArray())
    }

    /** The reports kept, by document. */
    fun reports(): List<String> = folder.names().filter { it.startsWith("$PREFIX$REPORT") && it.endsWith(".json") }
        .map { it.removePrefix("$PREFIX$REPORT").removeSuffix(".json") }

    companion object {
        private const val PREFIX = "cache-"
        const val REPORT = "report-"

        /** A name for a file: a document's slug is the deck's, so only its plain letters are kept. */
        private fun file(name: String) = PREFIX + name.filter { it.isLetterOrDigit() || it == '-' || it == '_' } + ".json"

        /** Forgets everything kept: the phone was signed out. */
        fun clear(folder: Folder) = folder.names().filter { it.startsWith(PREFIX) }.forEach(folder::remove)
    }
}

/**
 * Something the person did that hasn't reached the deck: an answer, an Approve All or a card's own Approve, made while
 * the deck couldn't be reached. Kept in the outbox and sent in order when it answers again; the deck still checks each
 * one (a report's version, a card's), so one that's out of date by then is refused, not carried out.
 */
@Serializable
data class Outgoing(
    val id: Long,
    val doc: String,
    /** What the person sees it as: the answer's words, "Approve All", a card's label. */
    val label: String,
    val answer: ReportAnswerAdd? = null,
    val report: ApproveReport? = null,
    val cards: ApproveAll? = null,
)

/**
 * The outbox on the phone (`outbox.json`), with the deck it's for, written whole before anything in it is sent and
 * after each answer (the pattern of Fleetlayer's app's Sender), so closing the app loses nothing.
 */
class OutboxFile(private val folder: Folder, private val deck: String) {
    private val list = ListSerializer(Outgoing.serializer())

    fun read(): List<Outgoing> {
        val text = folder.read(FILE)?.decodeToString() ?: return emptyList()
        return runCatching {
            val kept = DeckJson.parseToJsonElement(text).jsonObject
            if (kept["deck"]?.jsonPrimitive?.content != deck) return emptyList()
            DeckJson.decodeFromJsonElement(list, kept.getValue("items"))
        }.getOrDefault(emptyList())
    }

    fun write(items: List<Outgoing>) {
        if (items.isEmpty()) return folder.remove(FILE)
        val kept = buildJsonObject {
            put("deck", JsonPrimitive(deck))
            put("items", DeckJson.encodeToJsonElement(list, items))
        }
        folder.write(FILE, kept.toString().encodeToByteArray())
    }

    companion object {
        const val FILE = "outbox.json"
    }
}
