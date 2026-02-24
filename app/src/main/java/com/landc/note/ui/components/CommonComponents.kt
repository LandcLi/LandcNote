package com.landc.note.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.landc.note.R

sealed class BottomNavItem(
    val route: String,
    val icon: ImageVector,
    val titleRes: Int
) {
    object Notes : BottomNavItem("notes", Icons.Default.Description, R.string.notes)
    object Todos : BottomNavItem("todos", Icons.Default.CheckCircle, R.string.todos)
    object Search : BottomNavItem("search", Icons.Default.Search, R.string.search)
    object Settings : BottomNavItem("settings", Icons.Default.Settings, R.string.settings)
}

@Composable
fun AppBottomNavigation(
    currentRoute: String,
    onNavigate: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val items = listOf(
        BottomNavItem.Notes,
        BottomNavItem.Todos,
        BottomNavItem.Search,
        BottomNavItem.Settings
    )
    
    NavigationBar(
        modifier = modifier,
        tonalElevation = 8.dp
    ) {
        items.forEach { item ->
            NavigationBarItem(
                icon = { Icon(item.icon, contentDescription = null) },
                label = { Text(stringResource(item.titleRes)) },
                selected = currentRoute == item.route,
                onClick = { onNavigate(item.route) }
            )
        }
    }
}

@Composable
fun FabWithAnimation(
    visible: Boolean,
    onClick: () -> Unit,
    icon: ImageVector = Icons.Default.Add,
    contentDescription: String? = null
) {
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(),
        exit = fadeOut()
    ) {
        FloatingActionButton(
            onClick = onClick,
            shape = CircleShape,
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary
        ) {
            Icon(icon, contentDescription = contentDescription)
        }
    }
}

@Composable
fun EmptyState(
    message: String,
    modifier: Modifier = Modifier
) {
    Box(
        modifier = modifier.fillMaxSize(),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = message,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
    }
}

@Composable
fun LoadingIndicator(
    modifier: Modifier = Modifier
) {
    Box(
        modifier = modifier.fillMaxSize(),
        contentAlignment = Alignment.Center
    ) {
        CircularProgressIndicator()
    }
}

@Composable
fun PriorityChip(
    priority: com.landc.note.data.model.Priority,
    modifier: Modifier = Modifier
) {
    val (color, text) = when (priority) {
        com.landc.note.data.model.Priority.HIGH -> 
            MaterialTheme.colorScheme.error to "高"
        com.landc.note.data.model.Priority.MEDIUM -> 
            Color(0xFFFFA726) to "中"
        com.landc.note.data.model.Priority.LOW -> 
            Color(0xFF66BB6A) to "低"
        com.landc.note.data.model.Priority.NONE -> 
            return
    }
    
    Surface(
        modifier = modifier,
        shape = MaterialTheme.shapes.small,
        color = color.copy(alpha = 0.15f)
    ) {
        Text(
            text = text,
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
            style = MaterialTheme.typography.labelSmall,
            color = color
        )
    }
}

private val Icons.Default.Description: ImageVector
    get() = androidx.compose.material.icons.Icons.Default.Description
