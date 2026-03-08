package forever.landc.note.ui.notes

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import com.mohamedrejeb.richeditor.annotation.ExperimentalRichTextApi
import com.mohamedrejeb.richeditor.model.RichTextState
import com.mohamedrejeb.richeditor.model.rememberRichTextState
import com.mohamedrejeb.richeditor.ui.BasicRichTextEditor
import com.mohamedrejeb.richeditor.ui.material3.RichText

enum class EditorMode {
    PREVIEW,
    EDIT
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalRichTextApi::class)
@Composable
fun RichTextEditor(
    content: String,
    onContentChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    val richTextState = rememberRichTextState()
    var editorMode by remember { mutableStateOf(EditorMode.PREVIEW) }
    var showLinkDialog by remember { mutableStateOf(false) }
    var showCodeBlockDialog by remember { mutableStateOf(false) }
    var showImageDialog by remember { mutableStateOf(false) }
    var pendingImageUri by remember { mutableStateOf<Uri?>(null) }
    var isInitialized by remember { mutableStateOf(false) }

    // 初始化内容
    LaunchedEffect(content) {
        android.util.Log.d("RichTextEditor", "LaunchedEffect content triggered, content length: ${content.length}, isInitialized: $isInitialized")
        if (!isInitialized && content.isNotBlank()) {
            android.util.Log.d("RichTextEditor", "Initializing with content: $content")
            richTextState.setHtml(content)
            isInitialized = true
        }
    }



    val imagePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.GetContent()
    ) { uri: Uri? ->
        uri?.let {
            pendingImageUri = it
            showImageDialog = true
        }
    }

    Card(
        modifier = modifier.fillMaxSize(),
        shape = RoundedCornerShape(12.dp),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surface
        ),
        elevation = CardDefaults.cardElevation(defaultElevation = 2.dp)
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            EditorModeTabRow(
                selectedMode = editorMode,
                onModeSelected = { newMode ->
                    // 切换到编辑模式时，确保已初始化
                    if (newMode == EditorMode.EDIT && !isInitialized) {
                        android.util.Log.d("RichTextEditor", "Switching to EDIT mode, content length: ${content.length}")
                        if (content.isNotBlank()) {
                            android.util.Log.d("RichTextEditor", "Setting HTML content: $content")
                            richTextState.setHtml(content)
                        }
                        isInitialized = true
                    }
                    editorMode = newMode
                }
            )

            if (editorMode == EditorMode.EDIT) {
                RichTextToolbar(
                    richTextState = richTextState,
                    onLinkClick = { showLinkDialog = true },
                    onCodeBlockClick = { showCodeBlockDialog = true },
                    onImageClick = { imagePicker.launch("image/*") }
                )
                HorizontalDivider(thickness = 0.5.dp)
            }

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
            ) {
                when (editorMode) {
                    EditorMode.PREVIEW -> {
                        RichTextPreview(
                            richTextState = richTextState,
                            modifier = Modifier.fillMaxSize()
                        )
                    }
                    EditorMode.EDIT -> {
                        RichTextEditorContent(
                            richTextState = richTextState,
                            enabled = enabled,
                            onContentChange = onContentChange,
                            modifier = Modifier.fillMaxSize()
                        )
                    }
                }
            }
        }
    }

    if (showLinkDialog) {
        LinkInsertDialog(
            onDismiss = { showLinkDialog = false },
            onInsert = { text, url ->
                richTextState.toggleSpanStyle(
                    SpanStyle(
                        textDecoration = TextDecoration.Underline,
                        color = Color(0xFF0969DA)
                    )
                )
                showLinkDialog = false
            }
        )
    }

    if (showCodeBlockDialog) {
        CodeBlockInsertDialog(
            onDismiss = { showCodeBlockDialog = false },
            onInsert = { code, language ->
                richTextState.toggleSpanStyle(
                    SpanStyle(
                        fontFamily = FontFamily.Monospace,
                        background = Color(0xFFF6F8FA)
                    )
                )
                showCodeBlockDialog = false
            }
        )
    }

    if (showImageDialog && pendingImageUri != null) {
        ImageInsertDialog(
            imageUri = pendingImageUri!!,
            onDismiss = {
                showImageDialog = false
                pendingImageUri = null
            },
            onInsert = { altText ->
                // 图片插入功能暂时使用占位符，因为当前库版本可能不支持 addImage
                richTextState.toggleSpanStyle(
                    SpanStyle(
                        color = Color(0xFF0969DA),
                        textDecoration = TextDecoration.Underline
                    )
                )
                showImageDialog = false
                pendingImageUri = null
            }
        )
    }
}

@Composable
private fun EditorModeTabRow(
    selectedMode: EditorMode,
    onModeSelected: (EditorMode) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f))
            .padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.Start,
        verticalAlignment = Alignment.CenterVertically
    ) {
        EditorModeTab(
            selected = selectedMode == EditorMode.PREVIEW,
            onClick = { onModeSelected(EditorMode.PREVIEW) },
            icon = Icons.Outlined.Visibility,
            label = "预览"
        )
        Spacer(modifier = Modifier.width(16.dp))
        EditorModeTab(
            selected = selectedMode == EditorMode.EDIT,
            onClick = { onModeSelected(EditorMode.EDIT) },
            icon = Icons.Outlined.Edit,
            label = "编辑"
        )
    }
}

@Composable
private fun EditorModeTab(
    selected: Boolean,
    onClick: () -> Unit,
    icon: ImageVector,
    label: String
) {
    Surface(
        modifier = Modifier.clickable(onClick = onClick),
        shape = RoundedCornerShape(8.dp),
        color = if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
        contentColor = if (selected) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(18.dp)
            )
            Spacer(modifier = Modifier.width(6.dp))
            Text(
                text = label,
                style = MaterialTheme.typography.labelMedium
            )
        }
    }
}

@OptIn(ExperimentalRichTextApi::class)
@Composable
private fun RichTextPreview(
    richTextState: RichTextState,
    modifier: Modifier = Modifier
) {
    val scrollState = rememberScrollState()

    if (richTextState.annotatedString.isEmpty()) {
        Box(
            modifier = modifier,
            contentAlignment = Alignment.Center
        ) {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center
            ) {
                Icon(
                    imageVector = Icons.Outlined.Description,
                    contentDescription = null,
                    modifier = Modifier.size(48.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f)
                )
                Spacer(modifier = Modifier.height(12.dp))
                Text(
                    text = "开始编写笔记...",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f)
                )
            }
        }
    } else {
        Column(
            modifier = modifier
                .verticalScroll(scrollState)
                .padding(16.dp)
        ) {
            RichText(
                state = richTextState,
                modifier = Modifier.fillMaxWidth()
            )
        }
    }
}

@OptIn(ExperimentalRichTextApi::class)
@Composable
private fun RichTextEditorContent(
    richTextState: RichTextState,
    enabled: Boolean,
    onContentChange: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val scrollState = rememberScrollState()

    val currentSpanStyle = richTextState.currentSpanStyle
    var lastTextLength by remember { mutableIntStateOf(richTextState.annotatedString.length) }

    LaunchedEffect(richTextState.annotatedString.length) {
        val currentLength = richTextState.annotatedString.length
        val isDeleting = currentLength < lastTextLength
        lastTextLength = currentLength

        if (isDeleting && currentLength == 0) {
            richTextState.toggleSpanStyle(
                SpanStyle(
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Normal
                )
            )
        }
    }

    // 监听内容变化并通知父组件
    LaunchedEffect(richTextState.annotatedString) {
        val html = richTextState.toHtml()
        android.util.Log.d("RichTextEditorContent", "Content changed, html: $html")
        onContentChange(html)
    }

    BasicRichTextEditor(
        state = richTextState,
        modifier = modifier
            .padding(16.dp)
            .verticalScroll(scrollState),
        enabled = enabled,
        textStyle = MaterialTheme.typography.bodyLarge.copy(
            lineHeight = 28.sp,
            letterSpacing = 0.3.sp
        ),
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary)
    )
}

@OptIn(ExperimentalRichTextApi::class)
@Composable
private fun RichTextToolbar(
    richTextState: RichTextState,
    onLinkClick: () -> Unit,
    onCodeBlockClick: () -> Unit,
    onImageClick: () -> Unit
) {
    var showHeadingMenu by remember { mutableStateOf(false) }
    var showColorMenu by remember { mutableStateOf(false) }
    var showAlignMenu by remember { mutableStateOf(false) }

    val scrollState = rememberScrollState()

    val colors = listOf(
        Color.Black to "黑色",
        Color(0xFFE53935) to "红色",
        Color(0xFF1E88E5) to "蓝色",
        Color(0xFF43A047) to "绿色",
        Color(0xFFFB8C00) to "橙色",
        Color(0xFF8E24AA) to "紫色",
        Color(0xFFFDD835) to "黄色",
        Color(0xFF00ACC1) to "青色"
    )

    val currentSpanStyle = richTextState.currentSpanStyle

    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(scrollState)
                .padding(horizontal = 8.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            ToolbarButton(
                onClick = {
                    richTextState.toggleSpanStyle(SpanStyle(fontWeight = FontWeight.Bold))
                },
                isActive = currentSpanStyle.fontWeight == FontWeight.Bold,
                content = {
                    Text(
                        "B",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold
                    )
                },
                tooltip = "粗体"
            )

            ToolbarButton(
                onClick = {
                    richTextState.toggleSpanStyle(SpanStyle(fontStyle = FontStyle.Italic))
                },
                isActive = currentSpanStyle.fontStyle == FontStyle.Italic,
                content = {
                    Text(
                        "I",
                        style = MaterialTheme.typography.titleMedium,
                        fontStyle = FontStyle.Italic
                    )
                },
                tooltip = "斜体"
            )

            ToolbarButton(
                onClick = {
                    richTextState.toggleSpanStyle(SpanStyle(textDecoration = TextDecoration.Underline))
                },
                isActive = currentSpanStyle.textDecoration?.contains(TextDecoration.Underline) == true,
                content = {
                    Text(
                        "U",
                        style = MaterialTheme.typography.titleMedium,
                        textDecoration = TextDecoration.Underline
                    )
                },
                tooltip = "下划线"
            )

            ToolbarButton(
                onClick = {
                    richTextState.toggleSpanStyle(SpanStyle(textDecoration = TextDecoration.LineThrough))
                },
                isActive = currentSpanStyle.textDecoration?.contains(TextDecoration.LineThrough) == true,
                content = {
                    Text(
                        "S",
                        style = MaterialTheme.typography.titleMedium,
                        textDecoration = TextDecoration.LineThrough
                    )
                },
                tooltip = "删除线"
            )

            ToolbarDivider()

            Box {
                ToolbarButton(
                    onClick = { showHeadingMenu = true },
                    icon = Icons.Outlined.Title,
                    tooltip = "标题"
                )

                DropdownMenu(
                    expanded = showHeadingMenu,
                    onDismissRequest = { showHeadingMenu = false }
                ) {
                    data class HeadingItem(val fontSize: TextUnit?, val title: String, val displaySize: TextUnit)
                    listOf(
                        HeadingItem(null, "正文", 16.sp),
                        HeadingItem(32.sp, "标题 1", 32.sp),
                        HeadingItem(24.sp, "标题 2", 24.sp),
                        HeadingItem(20.sp, "标题 3", 20.sp),
                        HeadingItem(18.sp, "标题 4", 18.sp)
                    ).forEach { item ->
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = item.title,
                                    fontSize = item.displaySize,
                                    fontWeight = if (item.fontSize != null) FontWeight.Bold else FontWeight.Normal
                                )
                            },
                            onClick = {
                                if (item.fontSize != null) {
                                    richTextState.toggleSpanStyle(
                                        SpanStyle(
                                            fontSize = item.fontSize,
                                            fontWeight = FontWeight.Bold
                                        )
                                    )
                                } else {
                                    richTextState.toggleSpanStyle(
                                        SpanStyle(
                                            fontSize = 16.sp,
                                            fontWeight = FontWeight.Normal
                                        )
                                    )
                                }
                                showHeadingMenu = false
                            }
                        )
                    }
                }
            }

            ToolbarDivider()

            Box {
                ToolbarButton(
                    onClick = { showAlignMenu = true },
                    icon = Icons.Outlined.FormatAlignLeft,
                    tooltip = "对齐"
                )

                DropdownMenu(
                    expanded = showAlignMenu,
                    onDismissRequest = { showAlignMenu = false }
                ) {
                    data class AlignItem(val icon: ImageVector, val name: String, val align: TextAlign)
                    listOf(
                        AlignItem(Icons.Outlined.FormatAlignLeft, "左对齐", TextAlign.Start),
                        AlignItem(Icons.Outlined.FormatAlignCenter, "居中", TextAlign.Center),
                        AlignItem(Icons.Outlined.FormatAlignRight, "右对齐", TextAlign.End),
                        AlignItem(Icons.Outlined.FormatAlignJustify, "两端对齐", TextAlign.Justify)
                    ).forEach { item ->
                        DropdownMenuItem(
                            text = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(item.icon, contentDescription = null, modifier = Modifier.size(20.dp))
                                    Spacer(modifier = Modifier.width(8.dp))
                                    Text(item.name)
                                }
                            },
                            onClick = {
                                showAlignMenu = false
                            }
                        )
                    }
                }
            }

            ToolbarDivider()

            ToolbarButton(
                onClick = onLinkClick,
                icon = Icons.Outlined.Link,
                tooltip = "链接"
            )

            ToolbarButton(
                onClick = onCodeBlockClick,
                icon = Icons.Outlined.Code,
                tooltip = "代码块"
            )

            ToolbarButton(
                onClick = onImageClick,
                icon = Icons.Outlined.Image,
                tooltip = "图片"
            )

            ToolbarDivider()

            Box {
                ToolbarButton(
                    onClick = { showColorMenu = true },
                    icon = Icons.Outlined.FormatColorText,
                    tooltip = "文字颜色"
                )

                DropdownMenu(
                    expanded = showColorMenu,
                    onDismissRequest = { showColorMenu = false }
                ) {
                    colors.forEach { (color, name) ->
                        DropdownMenuItem(
                            text = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Box(
                                        modifier = Modifier
                                            .size(18.dp)
                                            .background(color, RoundedCornerShape(3.dp))
                                            .clip(RoundedCornerShape(3.dp))
                                    )
                                    Spacer(modifier = Modifier.width(10.dp))
                                    Text(name, style = MaterialTheme.typography.bodyMedium)
                                }
                            },
                            onClick = {
                                richTextState.toggleSpanStyle(SpanStyle(color = color))
                                showColorMenu = false
                            }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ToolbarButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    content: @Composable () -> Unit = {},
    tooltip: String = "",
    isActive: Boolean = false
) {
    val backgroundColor = if (isActive) {
        MaterialTheme.colorScheme.primaryContainer
    } else {
        Color.Transparent
    }
    val contentColor = if (isActive) {
        MaterialTheme.colorScheme.onPrimaryContainer
    } else {
        MaterialTheme.colorScheme.onSurfaceVariant
    }

    Surface(
        modifier = modifier
            .size(36.dp)
            .clip(RoundedCornerShape(6.dp)),
        color = backgroundColor,
        contentColor = contentColor
    ) {
        Box(
            modifier = Modifier
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onClick
                )
                .padding(6.dp),
            contentAlignment = Alignment.Center
        ) {
            if (icon != null) {
                Icon(
                    imageVector = icon,
                    contentDescription = tooltip,
                    modifier = Modifier.size(20.dp)
                )
            } else {
                content()
            }
        }
    }
}

@Composable
private fun ToolbarDivider() {
    Box(
        modifier = Modifier
            .height(24.dp)
            .width(1.dp)
            .padding(horizontal = 4.dp)
            .background(MaterialTheme.colorScheme.outlineVariant)
    )
}

@Composable
private fun LinkInsertDialog(
    onDismiss: () -> Unit,
    onInsert: (text: String, url: String) -> Unit
) {
    var text by remember { mutableStateOf("") }
    var url by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("插入链接") },
        text = {
            Column(
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    label = { Text("链接文字") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it },
                    label = { Text("链接地址") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    placeholder = { Text("https://") }
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onInsert(text.ifBlank { "链接" }, url.ifBlank { "https://" }) },
                enabled = url.isNotBlank()
            ) {
                Text("插入")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        }
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CodeBlockInsertDialog(
    onDismiss: () -> Unit,
    onInsert: (code: String, language: String) -> Unit
) {
    var code by remember { mutableStateOf("") }
    var language by remember { mutableStateOf("kotlin") }
    var expanded by remember { mutableStateOf(false) }

    val languages = listOf("kotlin", "java", "python", "javascript", "typescript", "html", "css", "sql", "bash", "json", "xml", "c", "cpp", "go", "rust")

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("插入代码块") },
        text = {
            Column(
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                ExposedDropdownMenuBox(
                    expanded = expanded,
                    onExpandedChange = { expanded = it }
                ) {
                    OutlinedTextField(
                        value = language,
                        onValueChange = {},
                        readOnly = true,
                        label = { Text("编程语言") },
                        trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = expanded) },
                        modifier = Modifier
                            .fillMaxWidth()
                            .menuAnchor()
                    )
                    ExposedDropdownMenu(
                        expanded = expanded,
                        onDismissRequest = { expanded = false }
                    ) {
                        languages.forEach { lang ->
                            DropdownMenuItem(
                                text = { Text(lang) },
                                onClick = {
                                    language = lang
                                    expanded = false
                                }
                            )
                        }
                    }
                }
                OutlinedTextField(
                    value = code,
                    onValueChange = { code = it },
                    label = { Text("代码内容") },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(120.dp),
                    maxLines = 5
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onInsert(code, language) },
                enabled = code.isNotBlank()
            ) {
                Text("插入")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        }
    )
}

@Composable
private fun ImageInsertDialog(
    imageUri: Uri,
    onDismiss: () -> Unit,
    onInsert: (altText: String) -> Unit
) {
    var altText by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("插入图片") },
        text = {
            Column(
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                AsyncImage(
                    model = ImageRequest.Builder(LocalContext.current)
                        .data(imageUri)
                        .crossfade(true)
                        .build(),
                    contentDescription = "预览图片",
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(150.dp)
                        .clip(RoundedCornerShape(8.dp)),
                    contentScale = androidx.compose.ui.layout.ContentScale.Fit
                )
                OutlinedTextField(
                    value = altText,
                    onValueChange = { altText = it },
                    label = { Text("图片描述（可选）") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            }
        },
        confirmButton = {
            TextButton(onClick = { onInsert(altText.ifBlank { "图片" }) }) {
                Text("插入")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        }
    )
}
