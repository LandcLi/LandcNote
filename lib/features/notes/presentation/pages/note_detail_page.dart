import 'dart:convert';
import 'package:flutter/material.dart';
import 'package:flutter_quill/flutter_quill.dart' as quill;
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/core/utils/core_error.dart';

class NoteDetailPage extends StatefulWidget {
  final String? documentId;
  final String? notebookId;
  final String? folderId;

  const NoteDetailPage({
    super.key,
    this.documentId,
    this.notebookId,
    this.folderId,
  });

  @override
  State<NoteDetailPage> createState() => _NoteDetailPageState();
}

class _NoteDetailPageState extends State<NoteDetailPage> {
  final _titleController = TextEditingController();
  late quill.QuillController _quillController;
  final _focusNode = FocusNode();
  Document? _document;
  bool _isEditing = false;
  bool _hasChanges = false;
  /// 上一次「已落盘」的正文快照，用来判断正文是否真的被改过。
  String _snapshot = '';

  @override
  void initState() {
    super.initState();
    _quillController = quill.QuillController.basic();
    _loadDocument();
    // 必须在 _loadDocument 之后挂：_loadContent 会用新的 controller 替换掉
    // 初始那个，替换过程中的 insert 属于程序化加载，不该算用户改动。
    _quillController.addListener(_onEditorChanged);
  }

  String get _currentContentJson =>
      jsonEncode(_quillController.document.toDelta().toJson());

  /// 正文（Quill）改动要置脏。
  ///
  /// 早先只有标题输入框的 onChanged 会置位，于是「只写正文、标题留空」时
  /// 保存按钮是禁用的，返回又因 canPop 直接放行 —— 这次输入整段丢失，
  /// 而且没有任何提示。core 侧的 auto_title 早已能把正文首行当标题，
  /// 卡点纯粹在 UI 没跟踪正文改动。
  ///
  /// 用「内容快照比对」而不是收到通知就置脏：Quill 在光标、选区变化时也会
  /// notify，无脑置脏会让「点一下编辑器」就变成有改动，返回时凭空多存一次。
  void _onEditorChanged() {
    if (_hasChanges) return;
    if (_currentContentJson != _snapshot) {
      setState(() => _hasChanges = true);
    }
  }

  void _loadDocument() {
    if (widget.documentId != null && widget.documentId != 'new') {
      _document = locator.noteService.getDocument(widget.documentId!);
      if (_document != null) {
        _titleController.text = _document!.title;
        _loadContent(_document!.content);
        _isEditing = true;
      }
    }
    // 加载完成的内容就是「已落盘」的基准，之后与它不同才算改动。
    _snapshot = _currentContentJson;
    setState(() {});
  }

  void _loadContent(String content) {
    try {
      if (content.isNotEmpty) {
        final jsonData = jsonDecode(content);
        _quillController = quill.QuillController(
          document: quill.Document.fromJson(jsonData),
          selection: const TextSelection.collapsed(offset: 0),
        );
      }
    } catch (e) {
      _quillController = quill.QuillController.basic();
      _quillController.document.insert(0, content);
    }
  }

  @override
  void dispose() {
    _quillController.removeListener(_onEditorChanged);
    _titleController.dispose();
    _quillController.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  /// 新建出来还什么都没填。这种状态下退出不该凭空产生一篇空笔记。
  bool get _isBlankDocument =>
      _titleController.text.trim().isEmpty &&
      _quillController.document.toPlainText().trim().isEmpty;

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: !_hasChanges,
      onPopInvokedWithResult: (didPop, result) async {
        if (!didPop && _hasChanges) {
          // 新建出来还是空的：直接退，别凭空落一篇空笔记。
          if (!_isEditing && _isBlankDocument) {
            if (mounted) Navigator.pop(context);
            return;
          }
          // 保存失败时**不能**退。原先是 await 完就 pop，catch 里已经 return 了，
          // 结果提示「失败」的同时页面也退了，正文彻底没了。
          final ok = await _saveDocument();
          // 保存成功才退：否则用户按了返回、内容也存了、页面却还停着，
          // 会以为没保存而再点一次。
          if (ok && mounted) Navigator.pop(context);
        }
      },
      child: Scaffold(
        appBar: AppBar(
          title: Text(_isEditing ? '编辑笔记' : '新建笔记'),
          actions: [
            if (_isEditing)
              IconButton(
                icon: Icon(
                  Icons.delete_outline,
                  color: Theme.of(context).colorScheme.error,
                ),
                onPressed: _deleteDocument,
              ),
            IconButton(
              icon: Icon(
                _document?.isFavorite == true ? Icons.star : Icons.star_border,
                // 已收藏用 tertiary（暗金）；未收藏不给色，走 AppBar 的 IconTheme
                // （onSurface 正文色），与列表页 ListTile 回退的 onSurfaceVariant 不同
                color: _document?.isFavorite == true
                    ? Theme.of(context).colorScheme.tertiary
                    : null,
              ),
              onPressed: _toggleFavorite,
            ),
            IconButton(
              icon: const Icon(Icons.save),
              onPressed: _hasChanges ? () => _saveDocument() : null,
            ),
          ],
        ),
        body: Column(
          children: [
            Expanded(
              child: SingleChildScrollView(
                padding: const EdgeInsets.all(16.0),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    TextField(
                      controller: _titleController,
                      decoration: const InputDecoration(
                        hintText: '标题',
                        border: InputBorder.none,
                        contentPadding: EdgeInsets.zero,
                      ),
                      style: Theme.of(context).textTheme.headlineSmall,
                      onChanged: (_) => setState(() => _hasChanges = true),
                    ),
                    const Divider(),
                    const SizedBox(height: 8),
                    SizedBox(
                      height: MediaQuery.of(context).size.height - 250,
                      child: quill.QuillEditor.basic(
                        controller: _quillController,
                        focusNode: _focusNode,
                        config: const quill.QuillEditorConfig(
                          placeholder: '开始输入...',
                          padding: EdgeInsets.zero,
                          autoFocus: false,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
            quill.QuillSimpleToolbar(
              controller: _quillController,
              config: const quill.QuillSimpleToolbarConfig(
                showAlignmentButtons: false,
                showBackgroundColorButton: false,
                showCenterAlignment: false,
                showCodeBlock: true,
                showColorButton: false,
                showDirection: false,
                showFontFamily: false,
                showFontSize: false,
                showHeaderStyle: true,
                showIndent: false,
                showInlineCode: true,
                showJustifyAlignment: false,
                showLeftAlignment: false,
                showLink: true,
                showListCheck: true,
                showListBullets: true,
                showListNumbers: true,
                showQuote: true,
                showRedo: true,
                showRightAlignment: false,
                showSearchButton: false,
                showSmallButton: false,
                showStrikeThrough: true,
                showSubscript: false,
                showSuperscript: false,
                showUnderLineButton: true,
                showUndo: true,
                multiRowsDisplay: false,
                toolbarIconAlignment: WrapAlignment.center,
                toolbarIconCrossAlignment: WrapCrossAlignment.center,
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// 返回是否真的存进去了。调用方（尤其是「返回时自动保存」）必须据此决定
  /// 能不能退出页面 —— 存失败还退，就是静默丢数据。
  Future<bool> _saveDocument() async {
    final title = _titleController.text.trim();

    final contentJson = _quillController.document.toDelta().toJson();
    final content = jsonEncode(contentJson);

    // 标题可以留空：此时由 core 按正文首行自动命名。
    // 早先这里 `if (title.isEmpty) return;` 直接静默放弃保存，
    // 用户写满三行正文、按返回，结果什么都没存进去，也收不到任何提示。
    Document saved;
    try {
      if (_isEditing && _document != null) {
        saved = await locator.noteService.saveDocumentWithContent(
          id: _document!.id,
          title: title,
          content: content,
        );
      } else {
        final notebookId =
            widget.notebookId ?? locator.noteService.notebooks.firstOrNull?.id;

        if (notebookId == null) {
          if (mounted) {
            ScaffoldMessenger.of(context).showSnackBar(
              const SnackBar(content: Text('请先创建笔记本')),
            );
          }
          return false;
        }

        saved = await locator.noteService.createDocument(
          notebookId: notebookId,
          title: title,
          content: content,
          folderId: widget.folderId,
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(coreErrorMessage(e))),
        );
      }
      return false;
    }

    _document = saved;
    _isEditing = true;
    // 标题可能是 core 自动补的，回填到输入框，否则用户不知道这篇被命名成了什么
    if (_titleController.text.trim() != saved.title) {
      _titleController.text = saved.title;
    }

    setState(() => _hasChanges = false);
    // 刚存进去的内容成为新的基准，之后再输入才算改动。
    _snapshot = _currentContentJson;

    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('已保存')),
      );
    }
    return true;
  }

  Future<void> _deleteDocument() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('确认删除'),
        content: const Text('确定要删除这篇笔记吗？'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text('删除', style: TextStyle(color: Theme.of(context).colorScheme.error)),
          ),
        ],
      ),
    );

    if (confirmed == true && _document != null) {
      await locator.noteService.deleteDocument(_document!.id);
      if (mounted) {
        Navigator.pop(context);
      }
    }
  }

  Future<void> _toggleFavorite() async {
    if (_document != null) {
      _document = _document!.copyWith(isFavorite: !_document!.isFavorite);
      await locator.noteService.updateDocument(_document!);
      setState(() {});
    }
  }
}
