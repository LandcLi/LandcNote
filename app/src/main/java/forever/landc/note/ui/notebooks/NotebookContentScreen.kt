package forever.landc.note.ui.notebooks

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import forever.landc.note.R
import forever.landc.note.data.model.ContentItem
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Folder
import forever.landc.note.data.model.Notebook
import forever.landc.note.ui.components.EmptyState
import forever.landc.note.ui.components.LoadingIndicator

@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun NotebookContentScreen(
    notebookId: String,
    onDocumentClick: (String) -> Unit,
    onBack: () -> Unit,
    viewModel: NotebookContentViewModel = hiltViewModel()
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    
    LaunchedEffect(notebookId) {
        viewModel.loadNotebook(notebookId)
    }
    
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(uiState.notebook?.name ?: "笔记本") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.Default.ArrowBack, contentDescription = "返回")
                    }
                }
            )
        }
    ) { paddingValues ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(paddingValues)
        ) {
            if (uiState.isLoading) {
                LoadingIndicator(modifier = Modifier.fillMaxSize())
            } else if (uiState.contentItems.isEmpty()) {
                EmptyState(
                    message = "点击右下角创建文档或分组",
                    modifier = Modifier.fillMaxSize()
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(vertical = 8.dp)
                ) {
                    items(
                        items = uiState.contentItems,
                        key = { it.id }
                    ) { item ->
                        when (item) {
                            is ContentItem.FolderItem -> {
                                FolderItem(
                                    item = item,
                                    onToggleExpand = { viewModel.toggleFolderExpanded(item.folder) },
                                    onClick = { viewModel.toggleFolderExpanded(item.folder) },
                                    onCreateFolder = { viewModel.showCreateFolderDialog(item.folder.id) },
                                    onCreateDocument = { viewModel.showCreateDocumentDialog(folderId = item.folder.id) },
                                    onRename = { viewModel.showRenameFolderDialog(item.folder) },
                                    onDelete = { viewModel.showDeleteFolderDialog(item.folder) },
                                    onMove = { viewModel.showMoveDialog(item.folder) }
                                )
                            }
                            is ContentItem.DocumentItem -> {
                                DocumentItem(
                                    item = item,
                                    onClick = { onDocumentClick(item.document.id) },
                                    onCreateDocument = { viewModel.showCreateDocumentDialog(folderId = item.document.folderId) },
                                    onRename = { viewModel.showRenameDocumentDialog(item.document) },
                                    onDelete = { viewModel.showDeleteDocumentDialog(item.document) },
                                    onMove = { viewModel.showMoveDocumentDialog(item.document) }
                                )
                            }
                        }
                    }
                }
            }
            
            Row(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = 16.dp, start = 16.dp, end = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                FloatingActionButton(
                    onClick = { viewModel.showSearchMode() },
                    shape = CircleShape,
                    containerColor = MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = MaterialTheme.colorScheme.onSecondaryContainer
                ) {
                    Icon(Icons.Default.Search, contentDescription = "搜索")
                }
                
                FloatingActionButton(
                    onClick = { viewModel.showQuickCreateMenu() },
                    shape = CircleShape,
                    containerColor = MaterialTheme.colorScheme.primary,
                    contentColor = MaterialTheme.colorScheme.onPrimary
                ) {
                    Icon(Icons.Default.Add, contentDescription = "新建")
                }
            }
        }
    }
    
    if (uiState.showQuickCreateMenu) {
        QuickCreateMenu(
            onDismiss = { viewModel.hideQuickCreateMenu() },
            onCreateDocument = { 
                viewModel.hideQuickCreateMenu()
                viewModel.showCreateDocumentDialog() 
            },
            onCreateFolder = { 
                viewModel.hideQuickCreateMenu()
                viewModel.showCreateFolderDialog() 
            }
        )
    }
    
    if (uiState.isSearchMode) {
        SearchDialog(
            query = uiState.searchQuery,
            results = uiState.searchResults,
            isSearching = uiState.isSearching,
            onQueryChange = { viewModel.updateSearchQuery(it) },
            onDismiss = { viewModel.hideSearchMode() },
            onDocumentClick = { docId ->
                viewModel.hideSearchMode()
                onDocumentClick(docId)
            }
        )
    }
    
    if (uiState.showCreateFolderDialog) {
        CreateFolderDialog(
            parentName = uiState.createFolderParentId?.let { viewModel.getFolderName(it) },
            parentDepth = uiState.createFolderParentDepth,
            onDismiss = { viewModel.hideCreateFolderDialog() },
            onConfirm = { name ->
                viewModel.createFolder(name)
                viewModel.hideCreateFolderDialog()
            }
        )
    }
    
    if (uiState.showCreateDocumentDialog) {
        CreateDocumentDialog(
            folderName = uiState.createDocumentFolderId?.let { viewModel.getFolderName(it) },
            onDismiss = { viewModel.hideCreateDocumentDialog() },
            onConfirm = { title ->
                viewModel.createDocument(title)
                viewModel.hideCreateDocumentDialog()
            }
        )
    }
    
    if (uiState.showRenameFolderDialog && uiState.renameFolder != null) {
        RenameFolderDialog(
            folder = uiState.renameFolder!!,
            onDismiss = { viewModel.hideRenameFolderDialog() },
            onConfirm = { name ->
                viewModel.renameFolder(name)
                viewModel.hideRenameFolderDialog()
            }
        )
    }
    
    if (uiState.showRenameDocumentDialog && uiState.renameDocument != null) {
        RenameDocumentDialog(
            document = uiState.renameDocument!!,
            onDismiss = { viewModel.hideRenameDocumentDialog() },
            onConfirm = { title ->
                viewModel.renameDocument(title)
                viewModel.hideRenameDocumentDialog()
            }
        )
    }
    
    uiState.showDeleteFolderDialog?.let { folder ->
        AlertDialog(
            onDismissRequest = { viewModel.hideDeleteFolderDialog() },
            title = { Text("删除分组") },
            text = { Text("确定要删除分组「${folder.name}」吗？其中的所有子分组和文档也将被删除。") },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.deleteFolder(folder)
                        viewModel.hideDeleteFolderDialog()
                    },
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error)
                ) {
                    Text(stringResource(R.string.delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { viewModel.hideDeleteFolderDialog() }) {
                    Text(stringResource(R.string.cancel))
                }
            }
        )
    }
    
    uiState.showDeleteDocumentDialog?.let { document ->
        AlertDialog(
            onDismissRequest = { viewModel.hideDeleteDocumentDialog() },
            title = { Text("删除文档") },
            text = { Text("确定要删除文档「${document.title}」吗？") },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.deleteDocument(document)
                        viewModel.hideDeleteDocumentDialog()
                    },
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error)
                ) {
                    Text(stringResource(R.string.delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { viewModel.hideDeleteDocumentDialog() }) {
                    Text(stringResource(R.string.cancel))
                }
            }
        )
    }
    
    if (uiState.showMoveFolderDialog && uiState.moveFolder != null) {
        MoveFolderDialog(
            folder = uiState.moveFolder!!,
            notebooks = uiState.notebooks,
            currentNotebookId = notebookId,
            onDismiss = { viewModel.hideMoveFolderDialog() },
            onConfirm = { notebookId ->
                viewModel.moveFolderToNotebook(uiState.moveFolder!!, notebookId)
                viewModel.hideMoveFolderDialog()
            }
        )
    }
    
    if (uiState.showMoveDocumentDialog && uiState.moveDocument != null) {
        MoveDocumentDialog(
            document = uiState.moveDocument!!,
            notebooks = uiState.notebooks,
            currentNotebookId = notebookId,
            onDismiss = { viewModel.hideMoveDocumentDialog() },
            onConfirm = { notebookId ->
                viewModel.moveDocumentToNotebook(uiState.moveDocument!!, notebookId)
                viewModel.hideMoveDocumentDialog()
            }
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun FolderItem(
    item: ContentItem.FolderItem,
    onToggleExpand: () -> Unit,
    onClick: () -> Unit,
    onCreateFolder: () -> Unit,
    onCreateDocument: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
    onMove: () -> Unit
) {
    var showMenu by remember { mutableStateOf(false) }
    val canCreateFolder = item.depth < 2
    
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = { showMenu = true }
            )
            .padding(horizontal = 16.dp, vertical = 2.dp),
        color = Color.Transparent,
        shape = RoundedCornerShape(8.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = (item.depth * 24).dp, top = 12.dp, bottom = 12.dp, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            IconButton(
                onClick = onToggleExpand,
                modifier = Modifier.size(24.dp)
            ) {
                Icon(
                    imageVector = if (item.isExpanded) Icons.Default.ExpandLess else Icons.Default.ExpandMore,
                    contentDescription = if (item.isExpanded) "折叠" else "展开",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
            
            Spacer(modifier = Modifier.width(8.dp))
            
            Icon(
                Icons.Default.Folder,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(20.dp)
            )
            
            Spacer(modifier = Modifier.width(8.dp))
            
            Text(
                text = item.name,
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )
            
            Box {
                IconButton(
                    onClick = { showMenu = true },
                    modifier = Modifier.size(24.dp)
                ) {
                    Icon(
                        Icons.Default.MoreVert,
                        contentDescription = "更多",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
                
                DropdownMenu(
                    expanded = showMenu,
                    onDismissRequest = { showMenu = false }
                ) {
                    if (canCreateFolder) {
                        DropdownMenuItem(
                            text = { Text("新建分组") },
                            leadingIcon = { Icon(Icons.Default.CreateNewFolder, null) },
                            onClick = {
                                onCreateFolder()
                                showMenu = false
                            }
                        )
                    }
                    DropdownMenuItem(
                        text = { Text("新建文档") },
                        leadingIcon = { Icon(Icons.Default.Description, null) },
                        onClick = {
                            onCreateDocument()
                            showMenu = false
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("重命名") },
                        leadingIcon = { Icon(Icons.Default.Edit, null) },
                        onClick = {
                            onRename()
                            showMenu = false
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("移动到其他笔记本") },
                        leadingIcon = { Icon(Icons.Default.DriveFileMove, null) },
                        onClick = {
                            onMove()
                            showMenu = false
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("删除", color = MaterialTheme.colorScheme.error) },
                        leadingIcon = { Icon(Icons.Default.Delete, null, tint = MaterialTheme.colorScheme.error) },
                        onClick = {
                            onDelete()
                            showMenu = false
                        }
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun DocumentItem(
    item: ContentItem.DocumentItem,
    onClick: () -> Unit,
    onCreateDocument: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
    onMove: () -> Unit
) {
    var showMenu by remember { mutableStateOf(false) }
    
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = { showMenu = true }
            )
            .padding(horizontal = 16.dp, vertical = 2.dp),
        color = Color.Transparent,
        shape = RoundedCornerShape(8.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = (item.depth * 24).dp, top = 12.dp, bottom = 12.dp, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Spacer(modifier = Modifier.width(32.dp))
            
            Icon(
                Icons.Default.Description,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(20.dp)
            )
            
            Spacer(modifier = Modifier.width(8.dp))
            
            Text(
                text = item.name,
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )
            
            Box {
                IconButton(
                    onClick = { showMenu = true },
                    modifier = Modifier.size(24.dp)
                ) {
                    Icon(
                        Icons.Default.MoreVert,
                        contentDescription = "更多",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
                
                DropdownMenu(
                    expanded = showMenu,
                    onDismissRequest = { showMenu = false }
                ) {
                    DropdownMenuItem(
                        text = { Text("新建文档") },
                        leadingIcon = { Icon(Icons.Default.Description, null) },
                        onClick = {
                            onCreateDocument()
                            showMenu = false
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("重命名") },
                        leadingIcon = { Icon(Icons.Default.Edit, null) },
                        onClick = {
                            onRename()
                            showMenu = false
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("移动到其他笔记本") },
                        leadingIcon = { Icon(Icons.Default.DriveFileMove, null) },
                        onClick = {
                            onMove()
                            showMenu = false
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("删除", color = MaterialTheme.colorScheme.error) },
                        leadingIcon = { Icon(Icons.Default.Delete, null, tint = MaterialTheme.colorScheme.error) },
                        onClick = {
                            onDelete()
                            showMenu = false
                        }
                    )
                }
            }
        }
    }
}

@Composable
private fun QuickCreateMenu(
    onDismiss: () -> Unit,
    onCreateDocument: () -> Unit,
    onCreateFolder: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("新建") },
        text = {
            Column {
                TextButton(
                    onClick = onCreateDocument,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Default.Description, contentDescription = null)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("新建文档")
                }
                TextButton(
                    onClick = onCreateFolder,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Default.CreateNewFolder, contentDescription = null)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("新建分组")
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        }
    )
}

@Composable
private fun SearchDialog(
    query: String,
    results: List<Document>,
    isSearching: Boolean,
    onQueryChange: (String) -> Unit,
    onDismiss: () -> Unit,
    onDocumentClick: (String) -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("搜索文档") },
        text = {
            Column {
                OutlinedTextField(
                    value = query,
                    onValueChange = onQueryChange,
                    placeholder = { Text("输入搜索关键词...") },
                    leadingIcon = { Icon(Icons.Default.Search, null) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                
                if (isSearching) {
                    Spacer(modifier = Modifier.height(16.dp))
                    Box(
                        modifier = Modifier.fillMaxWidth(),
                        contentAlignment = Alignment.Center
                    ) {
                        CircularProgressIndicator()
                    }
                } else if (results.isNotEmpty()) {
                    Spacer(modifier = Modifier.height(16.dp))
                    Text("搜索结果", style = MaterialTheme.typography.labelMedium)
                    Spacer(modifier = Modifier.height(8.dp))
                    LazyColumn(
                        modifier = Modifier.height(200.dp)
                    ) {
                        items(results) { doc ->
                            TextButton(
                                onClick = { onDocumentClick(doc.id) },
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Icon(Icons.Default.Description, null)
                                Spacer(modifier = Modifier.width(8.dp))
                                Text(doc.title)
                            }
                        }
                    }
                } else if (query.isNotBlank()) {
                    Spacer(modifier = Modifier.height(16.dp))
                    Text("未找到匹配的文档", style = MaterialTheme.typography.bodyMedium)
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text("关闭")
            }
        }
    )
}

@Composable
private fun CreateFolderDialog(
    parentName: String?,
    parentDepth: Int,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    var name by remember { mutableStateOf("") }
    val canCreate = parentDepth < 2
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (parentName != null) "创建子分组" else "创建分组") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (parentName != null) {
                    Text("父分组: $parentName", style = MaterialTheme.typography.bodyMedium)
                }
                if (!canCreate) {
                    Text(
                        "已达到最大分组嵌套深度（3层），无法在此处创建分组",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error
                    )
                } else {
                    OutlinedTextField(
                        value = name,
                        onValueChange = { name = it },
                        label = { Text("名称") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(name) },
                enabled = name.isNotBlank() && canCreate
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

@Composable
private fun CreateDocumentDialog(
    folderName: String?,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    var title by remember { mutableStateOf("") }
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("创建文档") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (folderName != null) {
                    Text("分组: $folderName", style = MaterialTheme.typography.bodyMedium)
                }
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = { Text("标题") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(title) },
                enabled = title.isNotBlank()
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

@Composable
private fun RenameFolderDialog(
    folder: Folder,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    var name by remember { mutableStateOf(folder.name) }
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("重命名分组") },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text("名称") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(name) },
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

@Composable
private fun RenameDocumentDialog(
    document: Document,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    var title by remember { mutableStateOf(document.title) }
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("重命名文档") },
        text = {
            OutlinedTextField(
                value = title,
                onValueChange = { title = it },
                label = { Text("标题") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(title) },
                enabled = title.isNotBlank()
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

@Composable
private fun MoveFolderDialog(
    folder: Folder,
    notebooks: List<Notebook>,
    currentNotebookId: String,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("移动到其他笔记本") },
        text = {
            LazyColumn {
                items(notebooks.filter { it.id != currentNotebookId }) { notebook ->
                    TextButton(
                        onClick = { onConfirm(notebook.id) },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(Icons.Default.Folder, null)
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(notebook.name)
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        }
    )
}

@Composable
private fun MoveDocumentDialog(
    document: Document,
    notebooks: List<Notebook>,
    currentNotebookId: String,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("移动到其他笔记本") },
        text = {
            LazyColumn {
                items(notebooks.filter { it.id != currentNotebookId }) { notebook ->
                    TextButton(
                        onClick = { onConfirm(notebook.id) },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(Icons.Default.Folder, null)
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(notebook.name)
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        }
    )
}
