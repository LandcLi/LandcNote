package com.landc.note.data.model

import kotlinx.datetime.Instant

data class SyncStatus(
    val lastSyncTime: Instant? = null,
    val isSyncing: Boolean = false,
    val hasError: Boolean = false,
    val errorMessage: String? = null,
    val pendingChanges: Int = 0
)

data class CloudConfig(
    val endpoint: String = "",
    val bucketName: String = "",
    val accessKeyId: String = "",
    val accessKeySecret: String = "",
    val region: String = "",
    val userId: String = "",
    val isEnabled: Boolean = false
)
