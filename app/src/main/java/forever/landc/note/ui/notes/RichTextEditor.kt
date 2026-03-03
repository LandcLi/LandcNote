package forever.landc.note.ui.notes

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RichTextEditor(
    content: String,
    onContentChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    var textFieldValue by remember {
        mutableStateOf(TextFieldValue(text = content))
    }
    
    // 当外部 content 变化时更新内部状态
    LaunchedEffect(content) {
        if (content != textFieldValue.text) {
            textFieldValue = TextFieldValue(text = content)
        }
    }
    
    Column(modifier = modifier) {
        // 工具栏
        RichTextToolbar(
            onBoldClick = {
                textFieldValue = applyStyle(textFieldValue, "**", "**")
                onContentChange(textFieldValue.text)
            },
            onItalicClick = {
                textFieldValue = applyStyle(textFieldValue, "*", "*")
                onContentChange(textFieldValue.text)
            },
            onUnderlineClick = {
                textFieldValue = applyStyle(textFieldValue, "<u>", "</u>")
                onContentChange(textFieldValue.text)
            },
            onStrikethroughClick = {
                textFieldValue = applyStyle(textFieldValue, "~~", "~~")
                onContentChange(textFieldValue.text)
            },
            onHeadingClick = { level ->
                val prefix = "#".repeat(level) + " "
                textFieldValue = addPrefixToLine(textFieldValue, prefix)
                onContentChange(textFieldValue.text)
            },
            onBulletListClick = {
                textFieldValue = addPrefixToLine(textFieldValue, "- ")
                onContentChange(textFieldValue.text)
            },
            onNumberListClick = {
                textFieldValue = addPrefixToLine(textFieldValue, "1. ")
                onContentChange(textFieldValue.text)
            },
            onQuoteClick = {
                textFieldValue = addPrefixToLine(textFieldValue, "> ")
                onContentChange(textFieldValue.text)
            },
            onCodeClick = {
                textFieldValue = applyStyle(textFieldValue, "`", "`")
                onContentChange(textFieldValue.text)
            },
            onLinkClick = {
                textFieldValue = applyStyle(textFieldValue, "[", "](url)")
                onContentChange(textFieldValue.text)
            }
        )
        
        Divider()
        
        // 编辑区域
        BasicTextField(
            value = textFieldValue,
            onValueChange = {
                textFieldValue = it
                onContentChange(it.text)
            },
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .padding(16.dp)
                .verticalScroll(rememberScrollState()),
            enabled = enabled,
            textStyle = TextStyle(
                fontSize = 16.sp,
                lineHeight = 24.sp
            ),
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.Sentences
            ),
            decorationBox = { innerTextField ->
                Box {
                    if (textFieldValue.text.isEmpty()) {
                        Text(
                            text = "开始输入内容...",
                            style = MaterialTheme.typography.bodyLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    innerTextField()
                }
            }
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun RichTextToolbar(
    onBoldClick: () -> Unit,
    onItalicClick: () -> Unit,
    onUnderlineClick: () -> Unit,
    onStrikethroughClick: () -> Unit,
    onHeadingClick: (Int) -> Unit,
    onBulletListClick: () -> Unit,
    onNumberListClick: () -> Unit,
    onQuoteClick: () -> Unit,
    onCodeClick: () -> Unit,
    onLinkClick: () -> Unit
) {
    var showHeadingMenu by remember { mutableStateOf(false) }
    
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp, vertical = 4.dp)
            .horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        // 粗体
        IconButton(onClick = onBoldClick, modifier = Modifier.size(36.dp)) {
            Text(
                "B",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold
            )
        }
        
        // 斜体
        IconButton(onClick = onItalicClick, modifier = Modifier.size(36.dp)) {
            Text(
                "I",
                style = MaterialTheme.typography.titleMedium,
                fontStyle = FontStyle.Italic
            )
        }
        
        // 删除线
        IconButton(onClick = onStrikethroughClick, modifier = Modifier.size(36.dp)) {
            Text(
                "S",
                style = MaterialTheme.typography.titleMedium,
                textDecoration = TextDecoration.LineThrough
            )
        }
        
        Divider(modifier = Modifier.height(24.dp).width(1.dp))
        
        // 标题
        Box {
            IconButton(onClick = { showHeadingMenu = true }, modifier = Modifier.size(36.dp)) {
                Icon(Icons.Default.Title, contentDescription = "标题")
            }
            
            DropdownMenu(
                expanded = showHeadingMenu,
                onDismissRequest = { showHeadingMenu = false }
            ) {
                DropdownMenuItem(
                    text = { Text("标题 1") },
                    onClick = {
                        onHeadingClick(1)
                        showHeadingMenu = false
                    }
                )
                DropdownMenuItem(
                    text = { Text("标题 2") },
                    onClick = {
                        onHeadingClick(2)
                        showHeadingMenu = false
                    }
                )
                DropdownMenuItem(
                    text = { Text("标题 3") },
                    onClick = {
                        onHeadingClick(3)
                        showHeadingMenu = false
                    }
                )
            }
        }
        
        Divider(modifier = Modifier.height(24.dp).width(1.dp))
        
        // 无序列表
        IconButton(onClick = onBulletListClick, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Default.FormatListBulleted, contentDescription = "无序列表")
        }
        
        // 有序列表
        IconButton(onClick = onNumberListClick, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Default.FormatListNumbered, contentDescription = "有序列表")
        }
        
        // 引用
        IconButton(onClick = onQuoteClick, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Default.FormatQuote, contentDescription = "引用")
        }
        
        Divider(modifier = Modifier.height(24.dp).width(1.dp))
        
        // 代码
        IconButton(onClick = onCodeClick, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Default.Code, contentDescription = "代码")
        }
        
        // 链接
        IconButton(onClick = onLinkClick, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Default.Link, contentDescription = "链接")
        }
    }
}

// 应用样式（如粗体、斜体等）
private fun applyStyle(
    textFieldValue: TextFieldValue,
    prefix: String,
    suffix: String
): TextFieldValue {
    val text = textFieldValue.text
    val selection = textFieldValue.selection
    
    return if (selection.start != selection.end) {
        // 有选中文本，在选中文本前后添加标记
        val selectedText = text.substring(selection.start, selection.end)
        val newText = text.substring(0, selection.start) + 
                      prefix + selectedText + suffix +
                      text.substring(selection.end)
        val newCursorPosition = selection.end + prefix.length + suffix.length
        TextFieldValue(
            text = newText,
            selection = TextRange(newCursorPosition)
        )
    } else {
        // 无选中文本，在光标位置插入标记
        val newText = text.substring(0, selection.start) + 
                      prefix + suffix +
                      text.substring(selection.start)
        val newCursorPosition = selection.start + prefix.length
        TextFieldValue(
            text = newText,
            selection = TextRange(newCursorPosition)
        )
    }
}

// 在行首添加前缀
private fun addPrefixToLine(
    textFieldValue: TextFieldValue,
    prefix: String
): TextFieldValue {
    val text = textFieldValue.text
    val selection = textFieldValue.selection
    
    // 找到当前行的开始位置
    val lineStart = text.lastIndexOf('\n', selection.start - 1) + 1
    
    val newText = text.substring(0, lineStart) + 
                  prefix + 
                  text.substring(lineStart)
    
    val newCursorPosition = selection.start + prefix.length
    
    return TextFieldValue(
        text = newText,
        selection = TextRange(newCursorPosition)
    )
}
