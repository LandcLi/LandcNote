package forever.landc.note.ui.notes

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import forever.landc.note.R
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Notebook
import forever.landc.note.ui.components.EmptyState
import forever.landc.note.ui.components.FabWithAnimation
import forever.landc.note.ui.components.LoadingIndicator
import kotlinx.datetime.Clock
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun NotesScreen(
    onNoteClick: (String) -> Unit,
    onCreateNote: () -> Unit,
    viewModel: NotesViewModel = hiltViewModel()
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    
    Scaffold(
        topBar = {
            TopAppBar(
                title = { 
                    Text(stringResource(R.string.notes)) 
                },
                actions = {
                    IconButton(onClick = { viewModel.showCreateNotebookDialog() }) {
                        Icon(Icons.Default.CreateNewFolder, contentDescription = "新建笔记本")
                    }
                }
            )
        },
        floatingActionButton = {
            FabWithAnimation(
                visible = uiState.selectedNotebook != null,
                onClick = onCreateNote,
                icon = Icons.Default.Add,
                contentDescription = stringResource(R.string.add_note)
            )
        }
    ) { paddingValues ->
        if (uiState.isLoading) {
            LoadingIndicator(modifier = Modifier.padding(paddingValues))
        } else if (uiState.notebooks.isEmpty()) {
            EmptyState(
                message = "点击右上角创建第一个笔记本",
                modifier = Modifier.padding(paddingValues)
            )
        } else {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(paddingValues)
            ) {
                NotebookSelector(
                    notebooks = uiState.notebooks,
                    selectedNotebook = uiState.selectedNotebook,
                    onSelect = { notebook: Notebook -> viewModel.selectNotebook(notebook) },
                    onLongPress = { notebook: Notebook -> viewModel.showDeleteNotebookDialog(notebook) }
                )
                
                if (uiState.documents.isEmpty()) {
                    EmptyState(
                        message = stringResource(R.string.no_notes),
                        modifier = Modifier.weight(1f)
                    )
                } else {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        items(
                            items = uiState.documents,
                            key = { document: Document -> document.id }
                        ) { document: Document ->
                            DocumentItem(
                                document = document,
                                onClick = { onNoteClick(document.id) },
                                onToggleFavorite = { viewModel.toggleFavorite(document) },
                                onDelete = { viewModel.deleteDocument(document) }
                            )
                        }
                    }
                }
            }
        }
    }
    
    if (uiState.showCreateNotebookDialog) {
        CreateNotebookDialog(
            onDismiss = { viewModel.hideCreateNotebookDialog() },
            onConfirm = { name: String, color: String ->
                viewModel.createNotebook(name, color)
                viewModel.hideCreateNotebookDialog()
            }
        )
    }
    
    uiState.showDeleteNotebookDialog?.let { notebook ->
        AlertDialog(
            onDismissRequest = { viewModel.hideDeleteNotebookDialog() },
            title = { Text("删除笔记本") },
            text = { Text("确定要删除笔记本「${notebook.name}」吗？其中的所有笔记也将被删除。") },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.deleteNotebook(notebook)
                        viewModel.hideDeleteNotebookDialog()
                    },
                    colors = ButtonDefaults.textButtonColors(
                        contentColor = MaterialTheme.colorScheme.error
                    )
                ) {
                    Text(stringResource(R.string.delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { viewModel.hideDeleteNotebookDialog() }) {
                    Text(stringResource(R.string.cancel))
                }
            }
        )
    }
}

@OptIn(ExperimentalFoundationApi::class, ExperimentalMaterial3Api::class)
@Composable
private fun NotebookSelector(
    notebooks: List<Notebook>,
    selectedNotebook: Notebook?,
    onSelect: (Notebook) -> Unit,
    onLongPress: (Notebook) -> Unit
) {
    LazyRow(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        items(notebooks) { notebook ->
            val isSelected = notebook.id == selectedNotebook?.id
            FilterChip(
                selected = isSelected,
                onClick = { onSelect(notebook) },
                modifier = Modifier.combinedClickable(
                    onClick = { onSelect(notebook) },
                    onLongClick = { onLongPress(notebook) }
                ),
                label = { Text(notebook.name) },
                leadingIcon = {
                    Box(
                        modifier = Modifier
                            .size(12.dp)
                            .clip(CircleShape)
                            .background(Color(android.graphics.Color.parseColor(notebook.color)))
                    )
                }
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun DocumentItem(
    document: Document,
    onClick: () -> Unit,
    onToggleFavorite: () -> Unit,
    onDelete: () -> Unit
) {
    var showMenu by remember { mutableStateOf(false) }
    
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = { showMenu = true }
            ),
        elevation = CardDefaults.cardElevation(defaultElevation = 2.dp)
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = document.title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                if (document.isFavorite) {
                    Icon(
                        Icons.Default.Star,
                        contentDescription = null,
                        tint = Color(0xFFFFC107),
                        modifier = Modifier.size(20.dp)
                    )
                }
            }
            
            if (document.content.isNotEmpty()) {
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = document.getPreview(100),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
            }
            
            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = formatDateTime(document.updatedAt),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
    }
    
    DropdownMenu(
        expanded = showMenu,
        onDismissRequest = { showMenu = false }
    ) {
        DropdownMenuItem(
            text = { 
                Text(if (document.isFavorite) "取消收藏" else "收藏") 
            },
            onClick = {
                onToggleFavorite()
                showMenu = false
            },
            leadingIcon = {
                Icon(
                    if (document.isFavorite) Icons.Default.StarBorder else Icons.Default.Star,
                    contentDescription = null
                )
            }
        )
        DropdownMenuItem(
            text = { Text(stringResource(R.string.delete)) },
            onClick = {
                onDelete()
                showMenu = false
            },
            leadingIcon = {
                Icon(Icons.Default.Delete, contentDescription = null)
            },
            colors = MenuDefaults.itemColors(
                textColor = MaterialTheme.colorScheme.error
            )
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CreateNotebookDialog(
    onDismiss: () -> Unit,
    onConfirm: (String, String) -> Unit
) {
    var name by remember { mutableStateOf("") }
    var selectedColor by remember { mutableStateOf("#2196F3") }
    
    val colors = listOf(
        "#2196F3" to "蓝色",
        "#4CAF50" to "绿色",
        "#FF5722" to "橙色",
        "#9C27B0" to "紫色",
        "#F44336" to "红色",
        "#00BCD4" to "青色"
    )
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("新建笔记本") },
        text = {
            Column {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("名称") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                
                Spacer(modifier = Modifier.height(16.dp))
                
                Text(
                    text = "选择颜色",
                    style = MaterialTheme.typography.labelLarge
                )
                
                Spacer(modifier = Modifier.height(8.dp))
                
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    colors.forEach { (color, _) ->
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .clip(CircleShape)
                                .background(Color(android.graphics.Color.parseColor(color)))
                                .then(
                                    if (selectedColor == color) {
                                        Modifier.padding(4.dp)
                                    } else {
                                        Modifier
                                    }
                                ),
                            contentAlignment = Alignment.Center
                        ) {
                            if (selectedColor == color) {
                                Icon(
                                    Icons.Default.Check,
                                    contentDescription = null,
                                    tint = Color.White,
                                    modifier = Modifier.size(20.dp)
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(name, selectedColor) },
                enabled = name.isNotBlank()
            ) {
                Text(stringResource(R.string.confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        }
    )
}

private fun formatDateTime(instant: kotlinx.datetime.Instant): String {
    val localDateTime = instant.toLocalDateTime(TimeZone.currentSystemDefault())
    return "${localDateTime.year}年${localDateTime.monthNumber}月${localDateTime.dayOfMonth}日 " +
           "${localDateTime.hour.toString().padStart(2, '0')}:" +
           "${localDateTime.minute.toString().padStart(2, '0')}"
}
