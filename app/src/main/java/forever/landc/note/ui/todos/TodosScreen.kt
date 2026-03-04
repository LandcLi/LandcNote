package forever.landc.note.ui.todos

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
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
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import forever.landc.note.R
import forever.landc.note.data.model.Priority
import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import forever.landc.note.ui.components.EmptyState
import forever.landc.note.ui.components.LoadingIndicator
import forever.landc.note.ui.components.PriorityChip
import kotlinx.datetime.LocalDateTime

@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun TodosScreen(
    onTaskClick: (String) -> Unit,
    onCreateTask: (String) -> Unit,
    viewModel: TodosViewModel = hiltViewModel()
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    
    Box(modifier = Modifier.fillMaxSize()) {
        Column(modifier = Modifier.fillMaxSize()) {
            TopAppBar(
                title = { 
                    if (uiState.isSearchActive) {
                        OutlinedTextField(
                            value = uiState.searchQuery,
                            onValueChange = { viewModel.updateSearchQuery(it) },
                            placeholder = { Text("搜索待办...") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                            leadingIcon = {
                                Icon(Icons.Default.Search, contentDescription = null)
                            },
                            trailingIcon = {
                                if (uiState.searchQuery.isNotEmpty()) {
                                    IconButton(onClick = { viewModel.updateSearchQuery("") }) {
                                        Icon(Icons.Default.Clear, contentDescription = "清除")
                                    }
                                }
                            }
                        )
                    } else {
                        Text(stringResource(R.string.todos))
                    }
                },
                actions = {
                    IconButton(onClick = { viewModel.setSearchActive(!uiState.isSearchActive) }) {
                        Icon(
                            if (uiState.isSearchActive) Icons.Default.Close else Icons.Default.Search,
                            contentDescription = if (uiState.isSearchActive) "关闭搜索" else "搜索"
                        )
                    }
                    IconButton(onClick = { viewModel.showCreateListDialog() }) {
                        Icon(Icons.Default.CreateNewFolder, contentDescription = "新建列表")
                    }
                }
            )
            
            Box(modifier = Modifier.weight(1f)) {
                if (uiState.isLoading) {
                    LoadingIndicator(modifier = Modifier.fillMaxSize())
                } else {
                    Column(
                        modifier = Modifier.fillMaxSize()
                    ) {
                        // 搜索时不显示视图标签和列表选择器
                        if (!uiState.isSearchActive) {
                            TaskViewTabs(
                                currentView = uiState.viewMode,
                                onViewChange = { viewModel.setViewMode(it) }
                            )

                            if (uiState.viewMode == TaskViewType.ALL) {
                                TaskListSelector(
                                    lists = uiState.taskLists,
                                    selectedList = uiState.selectedList,
                                    onSelect = { viewModel.selectList(it) },
                                    onLongPress = { viewModel.showDeleteListDialog(it) }
                                )
                            }
                        }
                        
                        // 搜索时过滤任务
                        val displayTasks = if (uiState.isSearchActive && uiState.searchQuery.isNotBlank()) {
                            uiState.tasks.filter { task ->
                                task.title.contains(uiState.searchQuery, ignoreCase = true) ||
                                task.description.contains(uiState.searchQuery, ignoreCase = true)
                            }
                        } else {
                            uiState.tasks
                        }

                        if (displayTasks.isEmpty()) {
                            EmptyState(
                                message = if (uiState.isSearchActive) "没有找到匹配的待办" else stringResource(R.string.no_tasks),
                                modifier = Modifier.weight(1f)
                            )
                        } else {
                            LazyColumn(
                                modifier = Modifier.fillMaxSize(),
                                contentPadding = PaddingValues(16.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                items(
                                    items = displayTasks,
                                    key = { it.id }
                                ) { task ->
                                    TaskItem(
                                        task = task,
                                        onClick = { onTaskClick(task.id) },
                                        onToggleComplete = { viewModel.toggleTaskCompletion(task) },
                                        onDelete = { viewModel.deleteTask(task) }
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        
        // FAB 放在 Box 的右下角（搜索时不显示）
        AnimatedVisibility(
            visible = uiState.selectedList != null && uiState.viewMode == TaskViewType.ALL && !uiState.isSearchActive,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(end = 16.dp, bottom = 80.dp)
        ) {
            FloatingActionButton(
                onClick = {
                    uiState.selectedList?.let { onCreateTask(it.id) }
                },
                shape = CircleShape,
                containerColor = MaterialTheme.colorScheme.primary,
                contentColor = MaterialTheme.colorScheme.onPrimary
            ) {
                Icon(Icons.Default.Add, contentDescription = stringResource(R.string.add_task))
            }
        }
    }
    
    if (uiState.showCreateListDialog) {
        CreateTaskListDialog(
            onDismiss = { viewModel.hideCreateListDialog() },
            onConfirm = { name, color ->
                viewModel.createList(name, color)
                viewModel.hideCreateListDialog()
            }
        )
    }
    
    uiState.showDeleteListDialog?.let { list ->
        AlertDialog(
            onDismissRequest = { viewModel.hideDeleteListDialog() },
            title = { Text("删除列表") },
            text = { Text("确定要删除列表「${list.name}」吗？其中的所有任务也将被删除。") },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.deleteList(list)
                        viewModel.hideDeleteListDialog()
                    },
                    colors = ButtonDefaults.textButtonColors(
                        contentColor = MaterialTheme.colorScheme.error
                    )
                ) {
                    Text(stringResource(R.string.delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { viewModel.hideDeleteListDialog() }) {
                    Text(stringResource(R.string.cancel))
                }
            }
        )
    }
}

@Composable
private fun TaskViewTabs(
    currentView: TaskViewType,
    onViewChange: (TaskViewType) -> Unit
) {
    val tabs = listOf(
        TaskViewType.TODAY to stringResource(R.string.today),
        TaskViewType.ALL to stringResource(R.string.all_tasks),
        TaskViewType.SCHEDULED to stringResource(R.string.scheduled),
        TaskViewType.COMPLETED to stringResource(R.string.completed)
    )
    
    ScrollableTabRow(
        selectedTabIndex = tabs.indexOfFirst { it.first == currentView }.coerceAtLeast(0),
        edgePadding = 16.dp,
        containerColor = Color.Transparent
    ) {
        tabs.forEach { (viewType, title) ->
            Tab(
                selected = viewType == currentView,
                onClick = { onViewChange(viewType) },
                text = { Text(title) }
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class, ExperimentalMaterial3Api::class)
@Composable
private fun TaskListSelector(
    lists: List<TaskList>,
    selectedList: TaskList?,
    onSelect: (TaskList) -> Unit,
    onLongPress: (TaskList) -> Unit
) {
    LazyRow(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        items(lists) { list ->
            val isSelected = list.id == selectedList?.id
            FilterChip(
                selected = isSelected,
                onClick = { onSelect(list) },
                modifier = Modifier.combinedClickable(
                    onClick = { onSelect(list) },
                    onLongClick = { onLongPress(list) }
                ),
                label = { Text(list.name) },
                leadingIcon = {
                    Box(
                        modifier = Modifier
                            .size(12.dp)
                            .clip(CircleShape)
                            .background(Color(android.graphics.Color.parseColor(list.color)))
                    )
                }
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TaskItem(
    task: Task,
    onClick: () -> Unit,
    onToggleComplete: () -> Unit,
    onDelete: () -> Unit
) {
    var showMenu by remember { mutableStateOf(false) }
    
    val backgroundColor by animateColorAsState(
        targetValue = if (task.isCompleted) 
            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f)
        else 
            MaterialTheme.colorScheme.surface,
        label = "backgroundColor"
    )
    
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = { showMenu = true }
            ),
        colors = CardDefaults.cardColors(containerColor = backgroundColor),
        elevation = CardDefaults.cardElevation(defaultElevation = 1.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Checkbox(
                checked = task.isCompleted,
                onCheckedChange = { onToggleComplete() }
            )
            
            Spacer(modifier = Modifier.width(12.dp))
            
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = task.title,
                    style = MaterialTheme.typography.titleMedium,
                    textDecoration = if (task.isCompleted) TextDecoration.LineThrough else null,
                    color = if (task.isCompleted) 
                        MaterialTheme.colorScheme.onSurfaceVariant 
                    else 
                        MaterialTheme.colorScheme.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
                
                if (task.description.isNotEmpty()) {
                    Spacer(modifier = Modifier.height(4.dp))
                    Text(
                        text = task.description,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                
                Spacer(modifier = Modifier.height(8.dp))
                
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    if (task.toPriorityEnum() != Priority.NONE) {
                        PriorityChip(priority = task.toPriorityEnum())
                    }
                    
                    task.dueDate?.let { _ ->
                        val isOverdue = task.isOverdue()
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Icon(
                                Icons.Default.Schedule,
                                contentDescription = null,
                                modifier = Modifier.size(14.dp),
                                tint = if (isOverdue) MaterialTheme.colorScheme.error
                                       else MaterialTheme.colorScheme.onSurfaceVariant
                            )
                            Text(
                                text = formatDateTime(task.toLocalDueDate()!!),
                                style = MaterialTheme.typography.labelSmall,
                                color = if (isOverdue) MaterialTheme.colorScheme.error
                                        else MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }
            }
            
            // 删除按钮
            IconButton(
                onClick = onDelete,
                modifier = Modifier.padding(start = 8.dp)
            ) {
                Icon(
                    imageVector = Icons.Default.Delete,
                    contentDescription = stringResource(R.string.delete),
                    tint = MaterialTheme.colorScheme.error
                )
            }
        }
    }
    
    DropdownMenu(
        expanded = showMenu,
        onDismissRequest = { showMenu = false }
    ) {
        DropdownMenuItem(
            text = { 
                Text(if (task.isCompleted) "标记未完成" else "标记完成") 
            },
            onClick = {
                onToggleComplete()
                showMenu = false
            },
            leadingIcon = {
                Icon(
                    if (task.isCompleted) Icons.Default.CheckBoxOutlineBlank 
                    else Icons.Default.CheckBox,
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

@Composable
private fun CreateTaskListDialog(
    onDismiss: () -> Unit,
    onConfirm: (String, String) -> Unit
) {
    var name by remember { mutableStateOf("") }
    var selectedColor by remember { mutableStateOf("#4CAF50") }
    
    val colors = listOf(
        "#4CAF50" to "绿色",
        "#2196F3" to "蓝色",
        "#FF5722" to "橙色",
        "#9C27B0" to "紫色",
        "#F44336" to "红色",
        "#00BCD4" to "青色"
    )
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("新建列表") },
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
                                .background(Color(android.graphics.Color.parseColor(color))),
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

private fun formatDateTime(dateTime: LocalDateTime): String {
    return "${dateTime.monthNumber}月${dateTime.dayOfMonth}日 " +
           "${dateTime.hour.toString().padStart(2, '0')}:" +
           "${dateTime.minute.toString().padStart(2, '0')}"
}
