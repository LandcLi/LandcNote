package forever.landc.note.ui.notes

import android.widget.Toast
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import forever.landc.note.R
import forever.landc.note.util.ExportManager

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NoteDetailScreen(
    noteId: String,
    onBack: () -> Unit,
    viewModel: NoteDetailViewModel = hiltViewModel()
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var showExportMenu by remember { mutableStateOf(false) }
    
    LaunchedEffect(noteId) {
        viewModel.loadNote(noteId)
    }
    
    LaunchedEffect(uiState.isSaved) {
        if (uiState.isSaved) {
            onBack()
        }
    }
    
    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Text(if (noteId == "new") "新建笔记" else "编辑笔记")
                },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.Default.ArrowBack, contentDescription = "返回")
                    }
                },
                actions = {
                    if (uiState.document != null) {
                        IconButton(onClick = { viewModel.toggleFavorite() }) {
                            Icon(
                                if (uiState.document?.isFavorite == true) 
                                    Icons.Default.Star 
                                else 
                                    Icons.Default.StarBorder,
                                contentDescription = "收藏"
                            )
                        }
                        
                        IconButton(onClick = { showExportMenu = true }) {
                            Icon(Icons.Default.Share, contentDescription = "导出")
                        }
                        
                        DropdownMenu(
                            expanded = showExportMenu,
                            onDismissRequest = { showExportMenu = false }
                        ) {
                            DropdownMenuItem(
                                text = { Text("导出为Markdown") },
                                onClick = {
                                    uiState.document?.let { doc ->
                                        val content = ExportManager.exportDocumentToMarkdown(doc)
                                        val fileName = ExportManager.generateExportFileName(
                                            doc.title.replace(" ", "_"),
                                            "md"
                                        )
                                        ExportManager.saveToFile(context, content, fileName)
                                            .onSuccess {
                                                Toast.makeText(context, "已保存到 $fileName", Toast.LENGTH_SHORT).show()
                                            }
                                            .onFailure {
                                                Toast.makeText(context, "保存失败: ${it.message}", Toast.LENGTH_SHORT).show()
                                            }
                                    }
                                    showExportMenu = false
                                },
                                leadingIcon = {
                                    Icon(Icons.Default.Description, contentDescription = null)
                                }
                            )
                            DropdownMenuItem(
                                text = { Text("分享内容") },
                                onClick = {
                                    uiState.document?.let { doc ->
                                        val content = ExportManager.exportDocumentToMarkdown(doc)
                                        ExportManager.shareText(context, content, doc.title)
                                    }
                                    showExportMenu = false
                                },
                                leadingIcon = {
                                    Icon(Icons.Default.Share, contentDescription = null)
                                }
                            )
                        }
                    }
                    
                    IconButton(
                        onClick = { viewModel.save() },
                        enabled = uiState.title.isNotBlank()
                    ) {
                        Icon(Icons.Default.Done, contentDescription = stringResource(R.string.save))
                    }
                }
            )
        }
    ) { paddingValues ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(paddingValues)
        ) {
            OutlinedTextField(
                value = uiState.title,
                onValueChange = { viewModel.updateTitle(it) },
                label = { Text(stringResource(R.string.title)) },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
                singleLine = true
            )
            
            Spacer(modifier = Modifier.height(12.dp))
            
            TagInput(
                tags = uiState.tags,
                onTagsChange = { viewModel.updateTags(it) },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
            )
            
            Spacer(modifier = Modifier.height(12.dp))
            
            // 文档类型选择（仅新建时显示）
            if (uiState.isNew) {
                DocumentTypeSelector(
                    selectedType = uiState.documentType,
                    onTypeSelected = { viewModel.updateDocumentType(it) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                )
                
                Spacer(modifier = Modifier.height(12.dp))
            }
            
            // 根据文档类型显示不同的编辑器
            DocumentEditor(
                content = uiState.content,
                onContentChange = { viewModel.updateContent(it) },
                documentType = uiState.documentType,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
            )
        }
    }
}
