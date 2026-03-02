package forever.landc.note.ui.todos

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import forever.landc.note.data.model.Task

data class BatchOperation(
    val type: BatchOperationType,
    val label: String,
    val icon: androidx.compose.ui.graphics.vector.ImageVector
)

enum class BatchOperationType {
    COMPLETE,
    UNCOMPLETE,
    DELETE,
    MOVE_TO_LIST,
    CHANGE_PRIORITY
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BatchOperationBar(
    selectedCount: Int,
    onOperation: (BatchOperationType) -> Unit,
    onClearSelection: () -> Unit,
    modifier: Modifier = Modifier
) {
    val operations = listOf(
        BatchOperation(BatchOperationType.COMPLETE, "完成", Icons.Default.Check),
        BatchOperation(BatchOperationType.UNCOMPLETE, "未完成", Icons.Default.CheckBoxOutlineBlank),
        BatchOperation(BatchOperationType.DELETE, "删除", Icons.Default.Delete),
        BatchOperation(BatchOperationType.MOVE_TO_LIST, "移动", Icons.Default.DriveFileMove),
        BatchOperation(BatchOperationType.CHANGE_PRIORITY, "优先级", Icons.Default.Flag)
    )
    
    Surface(
        modifier = modifier,
        color = MaterialTheme.colorScheme.primaryContainer,
        tonalElevation = 8.dp
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "已选择 $selectedCount 项",
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onPrimaryContainer
            )
            
            Spacer(modifier = Modifier.weight(1f))
            
            IconButton(onClick = onClearSelection) {
                Icon(
                    Icons.Default.Close,
                    contentDescription = "取消选择",
                    tint = MaterialTheme.colorScheme.onPrimaryContainer
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BatchOperationSheet(
    visible: Boolean,
    onDismiss: () -> Unit,
    onOperation: (BatchOperationType) -> Unit
) {
    if (visible) {
        ModalBottomSheet(
            onDismissRequest = onDismiss
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp)
            ) {
                Text(
                    text = "批量操作",
                    style = MaterialTheme.typography.titleLarge
                )
                
                Spacer(modifier = Modifier.height(16.dp))
                
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceEvenly
                ) {
                    BatchOperationItem(
                        icon = Icons.Default.Check,
                        label = "标记完成",
                        onClick = {
                            onOperation(BatchOperationType.COMPLETE)
                            onDismiss()
                        }
                    )
                    
                    BatchOperationItem(
                        icon = Icons.Default.CheckBoxOutlineBlank,
                        label = "标记未完成",
                        onClick = {
                            onOperation(BatchOperationType.UNCOMPLETE)
                            onDismiss()
                        }
                    )
                    
                    BatchOperationItem(
                        icon = Icons.Default.Delete,
                        label = "删除",
                        onClick = {
                            onOperation(BatchOperationType.DELETE)
                            onDismiss()
                        },
                        isDestructive = true
                    )
                }
                
                Spacer(modifier = Modifier.height(16.dp))
                
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceEvenly
                ) {
                    BatchOperationItem(
                        icon = Icons.Default.DriveFileMove,
                        label = "移动到列表",
                        onClick = {
                            onOperation(BatchOperationType.MOVE_TO_LIST)
                            onDismiss()
                        }
                    )
                    
                    BatchOperationItem(
                        icon = Icons.Default.Flag,
                        label = "修改优先级",
                        onClick = {
                            onOperation(BatchOperationType.CHANGE_PRIORITY)
                            onDismiss()
                        }
                    )
                }
                
                Spacer(modifier = Modifier.height(32.dp))
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BatchOperationItem(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    onClick: () -> Unit,
    isDestructive: Boolean = false
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier.padding(8.dp)
    ) {
        FilledTonalIconButton(
            onClick = onClick,
            colors = IconButtonDefaults.filledTonalIconButtonColors(
                containerColor = if (isDestructive) 
                    MaterialTheme.colorScheme.errorContainer 
                else 
                    MaterialTheme.colorScheme.surfaceVariant,
                contentColor = if (isDestructive) 
                    MaterialTheme.colorScheme.error 
                else 
                    MaterialTheme.colorScheme.onSurfaceVariant
            )
        ) {
            Icon(icon, contentDescription = label)
        }
        
        Spacer(modifier = Modifier.height(4.dp))
        
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = if (isDestructive) 
                MaterialTheme.colorScheme.error 
            else 
                MaterialTheme.colorScheme.onSurfaceVariant
        )
    }
}

@Composable
fun SelectableTaskItem(
    task: Task,
    isSelected: Boolean,
    onSelect: () -> Unit,
    onClick: () -> Unit,
    onToggleComplete: () -> Unit,
    modifier: Modifier = Modifier
) {
    Card(
        modifier = modifier,
        colors = CardDefaults.cardColors(
            containerColor = if (isSelected) 
                MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.5f)
            else 
                MaterialTheme.colorScheme.surface
        )
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Checkbox(
                checked = isSelected,
                onCheckedChange = { onSelect() }
            )
            
            Spacer(modifier = Modifier.width(12.dp))
            
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = task.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = if (task.isCompleted) 
                        MaterialTheme.colorScheme.onSurfaceVariant 
                    else 
                        MaterialTheme.colorScheme.onSurface
                )
                
                if (task.description.isNotEmpty()) {
                    Text(
                        text = task.description,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        }
    }
}
