package forever.landc.note.data.storage

import androidx.room.TypeConverter
import forever.landc.note.data.model.DocumentType
import kotlinx.datetime.Instant

class Converters {
    @TypeConverter
    fun fromInstant(instant: Instant?): Long? {
        return instant?.toEpochMilliseconds()
    }

    @TypeConverter
    fun toInstant(epochMillis: Long?): Instant? {
        return epochMillis?.let { Instant.fromEpochMilliseconds(it) }
    }

    @TypeConverter
    fun fromStringList(list: List<String>?): String? {
        return list?.joinToString(",")
    }

    @TypeConverter
    fun toStringList(value: String?): List<String> {
        return value?.split(",")?.filter { it.isNotEmpty() } ?: emptyList()
    }

    @TypeConverter
    fun fromDocumentType(type: DocumentType?): String? {
        return type?.name
    }

    @TypeConverter
    fun toDocumentType(value: String?): DocumentType? {
        return value?.let { DocumentType.valueOf(it) }
    }
}
