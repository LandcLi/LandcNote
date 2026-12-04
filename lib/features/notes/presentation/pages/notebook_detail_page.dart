import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/core/utils/core_error.dart';
import 'package:landc_note/features/notes/presentation/pages/note_detail_page.dart';

class NotebookDetailPage extends StatefulWidget {
  final String notebookId;
  final String? highlightDocumentId;

  const NotebookDetailPage({
    super.key,
    required this.notebookId,
    this.highlightDocumentId,
  });

  @override
  State<NotebookDetailPage> createState() => _NotebookDetailPageState();
}

class _NotebookDetailPageState extends State<NotebookDetailPage> {
  final Set<String> _expandedFolders = {};
  bool _isSearching = false;
  final _searchController = TextEditingController();
  String _searchQuery = '';

  @override
  void initState() {
    super.initState();
    if (widget.highlightDocumentId != null) {
      final doc = locator.noteService.getDocument(widget.highlightDocumentId!);
      if (doc != null && doc.folderId != null) {
        _expandedFolders.add(doc.folderId!);
        _expandParentFolders(doc.folderId!);
      }
    }
  }

  void _expandParentFolders(String folderId) {
    final folder =
        locator.noteService.folders.where((f) => f.id == folderId).firstOrNull;
    if (folder != null && folder.parentId != null) {
      _expandedFolders.add(folder.parentId!);
      _expandParentFolders(folder.parentId!);
    }
  }

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  void _toggleSearch() {
    setState(() {
      _isSearching = !_isSearching;
      if (!_isSearching) {
        _searchController.clear();
        _searchQuery = '';
      }
    });
  }

  void _toggleFolder(String folderId) {
    setState(() {
      if (_expandedFolders.contains(folderId)) {
        _expandedFolders.remove(folderId);
      } else {
        _expandedFolders.add(folderId);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final notebook = locator.noteService.getNotebook(widget.notebookId);

    return Scaffold(
      appBar: AppBar(
        title: _isSearching
            ? TextField(
                controller: _searchController,
                autofocus: true,
                decoration: const InputDecoration(
                  hintText: '搜索当前笔记本...',
                  border: InputBorder.none,
                ),
                onChanged: (value) {
                  setState(() => _searchQuery = value);
                },
              )
            : Text(notebook?.name ?? '笔记本'),
        actions: [
          IconButton(
            icon: Icon(_isSearching ? Icons.close : Icons.search),
            onPressed: _toggleSearch,
          ),
          PopupMenuButton<String>(
            onSelected: _handleAction,
            itemBuilder: (context) => [
              const PopupMenuItem(value: 'new_note', child: Text('新建笔记')),
              const PopupMenuItem(value: 'new_folder', child: Text('新建分组')),
            ],
          ),
        ],
      ),
      body: _isSearching ? _buildSearchResults() : _buildContent(),
    );
  }

  Widget _buildSearchResults() {
    if (_searchQuery.isEmpty) {
      return const Center(child: Text('输入关键词搜索笔记'));
    }

    final results = locator.noteService
        .searchDocuments(_searchQuery, notebookId: widget.notebookId);

    if (results.isEmpty) {
      return const Center(child: Text('未找到相关笔记'));
    }

    return ListView.builder(
      itemCount: results.length,
      itemBuilder: (context, index) {
        final doc = results[index];
        String? folderPath;
        if (doc.folderId != null) {
          folderPath = _getFolderPath(doc.folderId!);
        }
        return ListTile(
          leading: Icon(
            Icons.description_outlined,
            color: Theme.of(context).colorScheme.primary,
          ),
          title: Text(doc.title),
          subtitle: folderPath != null
              ? Text(folderPath, maxLines: 1, overflow: TextOverflow.ellipsis)
              : null,
          onTap: () => _openDocument(doc),
        );
      },
    );
  }

  String _getFolderPath(String folderId) {
    final parts = <String>[];
    String? currentId = folderId;
    while (currentId != null) {
      final folder = locator.noteService.folders
          .where((f) => f.id == currentId)
          .firstOrNull;
      if (folder == null) break;
      parts.insert(0, folder.name);
      currentId = folder.parentId;
    }
    return parts.join(' / ');
  }

  Widget _buildContent() {
    final items = _buildItemsList(null, 0);

    if (items.isEmpty) {
      final muted = Theme.of(context).colorScheme.onSurfaceVariant;
      return Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(Icons.note_add_outlined, size: 64, color: muted.withValues(alpha: 0.5)),
            const SizedBox(height: 16),
            Text('暂无内容', style: TextStyle(color: muted)),
            const SizedBox(height: 8),
            Text('点击右上角菜单创建笔记或分组',
                style: TextStyle(color: muted, fontSize: 12)),
          ],
        ),
      );
    }

    return ListView.builder(
      itemCount: items.length,
      itemBuilder: (context, index) {
        final item = items[index];
        return _buildItemTile(item);
      },
    );
  }

  List<_NotebookItem> _buildItemsList(String? parentFolderId, int depth) {
    final items = <_NotebookItem>[];

    final folders = locator.noteService.getFoldersByNotebook(
      widget.notebookId,
      parentId: parentFolderId,
    );

    for (final folder in folders) {
      final isExpanded = _expandedFolders.contains(folder.id);
      items.add(_NotebookItem(
        folder: folder,
        depth: depth,
        isExpanded: isExpanded,
      ));

      if (isExpanded) {
        items.addAll(_buildItemsList(folder.id, depth + 1));
      }
    }

    final documents = locator.noteService
        .getDocumentsByFolder(parentFolderId, widget.notebookId);
    for (final doc in documents) {
      items.add(_NotebookItem(document: doc, depth: depth));
    }

    return items;
  }

  Widget _buildItemTile(_NotebookItem item) {
    final indent = item.depth * 16.0;

    if (item.isFolder) {
      final folder = item.folder!;
      return Container(
        padding: EdgeInsets.only(left: indent),
        decoration: item.depth > 0
            ? BoxDecoration(
                border: Border(
                  left: BorderSide(
                    color: Theme.of(context).colorScheme.outlineVariant,
                    width: 1,
                  ),
                ),
              )
            : null,
        child: ListTile(
          leading: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                item.isExpanded ? Icons.expand_more : Icons.chevron_right,
                size: 20,
              ),
              Icon(
                item.isExpanded ? Icons.folder_open : Icons.folder_outlined,
                color: Theme.of(context).colorScheme.tertiary,
              ),
            ],
          ),
          title: Text(folder.name),
          trailing: PopupMenuButton<String>(
            onSelected: (value) => _handleFolderAction(folder, value),
            itemBuilder: (context) => [
              const PopupMenuItem(value: 'new_note', child: Text('新建笔记')),
              // 入口一律给出，不做客户端预判：层级上限是 core 的规则。
              // 这里先藏起来的话，core 的「参数错误：已达到最大层级限制（3层）」
              // 永远不会出现在界面上，「规则确实来自 Rust」也就无从验证。
              // 真超层时由创建对话框原样展示 core 的文案。
              const PopupMenuItem(
                  value: 'new_subfolder', child: Text('新建子分组')),
              const PopupMenuItem(value: 'rename', child: Text('重命名')),
              const PopupMenuItem(value: 'delete', child: Text('删除')),
            ],
          ),
          onTap: () => _toggleFolder(folder.id),
        ),
      );
    } else {
      final doc = item.document!;
      final isHighlighted = doc.id == widget.highlightDocumentId;
      return Container(
        padding: EdgeInsets.only(left: indent),
        decoration: item.depth > 0
            ? BoxDecoration(
                border: Border(
                  left: BorderSide(
                    color: Theme.of(context).colorScheme.outlineVariant,
                    width: 1,
                  ),
                ),
              )
            : null,
        child: ListTile(
          leading: Icon(
            doc.isFavorite ? Icons.star : Icons.description_outlined,
            color: doc.isFavorite ? Theme.of(context).colorScheme.tertiary : null,
          ),
          title: Text(
            doc.title,
            style: isHighlighted
                ? TextStyle(
                    fontWeight: FontWeight.w600,
                    color: Theme.of(context).colorScheme.primary,
                  )
                : null,
          ),
          trailing: PopupMenuButton<String>(
            onSelected: (value) => _handleDocumentAction(doc, value),
            itemBuilder: (context) => [
              PopupMenuItem(
                value: 'favorite',
                child: Text(doc.isFavorite ? '取消收藏' : '收藏'),
              ),
              const PopupMenuItem(value: 'delete', child: Text('删除')),
            ],
          ),
          onTap: () => _openDocument(doc),
        ),
      );
    }
  }

  void _openDocument(Document doc) {
    Navigator.push(
      context,
      MaterialPageRoute(
        builder: (context) => NoteDetailPage(documentId: doc.id),
      ),
    ).then((_) => setState(() {}));
  }

  void _handleAction(String action) {
    switch (action) {
      case 'new_note':
        _createDocument();
        break;
      case 'new_folder':
        _createFolder();
        break;
    }
  }

  void _createDocument({String? folderId}) {
    Navigator.push(
      context,
      MaterialPageRoute(
        builder: (context) => NoteDetailPage(
          notebookId: widget.notebookId,
          folderId: folderId,
        ),
      ),
    ).then((_) => setState(() {}));
  }

  void _createFolder({String? parentId}) {
    final controller = TextEditingController();
    // 提前取出 messenger：对话框 pop 之后它自己的 context 就失效了，
    // 而 core 的拒绝文案恰恰要在 pop 之后才展示（否则错误会跟着对话框一起消失）。
    final messenger = ScaffoldMessenger.of(context);
    showDialog(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: const Text('新建分组'),
        content: TextField(
          controller: controller,
          decoration: const InputDecoration(
            labelText: '分组名称',
            hintText: '请输入分组名称',
          ),
          autofocus: true,
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(dialogContext),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () async {
              if (controller.text.isNotEmpty) {
                try {
                  await locator.noteService.createFolder(
                    notebookId: widget.notebookId,
                    name: controller.text,
                    parentId: parentId,
                  );
                  Navigator.pop(dialogContext);
                  setState(() {});
                } catch (e) {
                  // 超层时这里就是 core 的原文：「参数错误：已达到最大层级限制（3层）」
                  Navigator.pop(dialogContext);
                  messenger.showSnackBar(
                    SnackBar(content: Text(coreErrorMessage(e))),
                  );
                }
              }
            },
            child: const Text('创建'),
          ),
        ],
      ),
    );
  }

  void _handleFolderAction(Folder folder, String action) {
    switch (action) {
      case 'new_note':
        _createDocument(folderId: folder.id);
        break;
      case 'new_subfolder':
        _createFolder(parentId: folder.id);
        break;
      case 'rename':
        _renameFolder(folder);
        break;
      case 'delete':
        _deleteFolder(folder);
        break;
    }
  }

  void _renameFolder(Folder folder) {
    final controller = TextEditingController(text: folder.name);
    showDialog(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('重命名分组'),
        content: TextField(
          controller: controller,
          decoration: const InputDecoration(labelText: '分组名称'),
          autofocus: true,
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () async {
              if (controller.text.isNotEmpty) {
                await locator.noteService.updateFolder(
                  folder.copyWith(name: controller.text),
                );
                Navigator.pop(context);
                setState(() {});
              }
            },
            child: const Text('确定'),
          ),
        ],
      ),
    );
  }

  void _deleteFolder(Folder folder) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('确认删除'),
        content: Text('确定要删除分组"${folder.name}"吗？\n该分组下的所有内容都将被删除。'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(
              '删除',
              style: TextStyle(color: Theme.of(context).colorScheme.error),
            ),
          ),
        ],
      ),
    );

    if (confirmed == true) {
      await locator.noteService.deleteFolder(folder.id);
      setState(() {});
    }
  }

  void _handleDocumentAction(Document doc, String action) async {
    switch (action) {
      case 'favorite':
        await locator.noteService.updateDocument(
          doc.copyWith(isFavorite: !doc.isFavorite),
        );
        setState(() {});
        break;
      case 'delete':
        final confirmed = await showDialog<bool>(
          context: context,
          builder: (context) => AlertDialog(
            title: const Text('确认删除'),
            content: Text('确定要删除笔记"${doc.title}"吗？'),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: const Text('取消'),
              ),
              TextButton(
                onPressed: () => Navigator.pop(context, true),
                child: Text(
                  '删除',
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ],
          ),
        );

        if (confirmed == true) {
          await locator.noteService.deleteDocument(doc.id);
          setState(() {});
        }
        break;
    }
  }
}

class _NotebookItem {
  final Folder? folder;
  final Document? document;
  final int depth;
  final bool isExpanded;

  _NotebookItem({
    this.folder,
    this.document,
    required this.depth,
    this.isExpanded = false,
  });

  bool get isFolder => folder != null;
}
