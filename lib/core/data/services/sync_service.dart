class SyncConfig {
  final String endpoint;
  final String bucket;
  final String? accessKey;
  final String? secretKey;
  final String? region;
  final bool isEnabled;

  SyncConfig({
    required this.endpoint,
    required this.bucket,
    this.accessKey,
    this.secretKey,
    this.region,
    this.isEnabled = false,
  });

  Map<String, dynamic> toJson() {
    return {
      'endpoint': endpoint,
      'bucket': bucket,
      'accessKey': accessKey,
      'secretKey': secretKey,
      'region': region,
      'isEnabled': isEnabled,
    };
  }

  factory SyncConfig.fromJson(Map<String, dynamic> json) {
    return SyncConfig(
      endpoint: json['endpoint'] as String? ?? '',
      bucket: json['bucket'] as String? ?? '',
      accessKey: json['accessKey'] as String?,
      secretKey: json['secretKey'] as String?,
      region: json['region'] as String?,
      isEnabled: json['isEnabled'] as bool? ?? false,
    );
  }

  SyncConfig copyWith({
    String? endpoint,
    String? bucket,
    String? accessKey,
    String? secretKey,
    String? region,
    bool? isEnabled,
  }) {
    return SyncConfig(
      endpoint: endpoint ?? this.endpoint,
      bucket: bucket ?? this.bucket,
      accessKey: accessKey ?? this.accessKey,
      secretKey: secretKey ?? this.secretKey,
      region: region ?? this.region,
      isEnabled: isEnabled ?? this.isEnabled,
    );
  }
}

class SyncService {
  SyncConfig? _config;

  /// 永远是 null：没有任何一次同步真的发生过。保留这个 getter 是为了
  /// 不让旧调用方编译失败 —— 但它现在只回答「从未同步」。
  DateTime? get lastSync => null;

  bool get isSyncing => false;

  SyncConfig? get config => _config;

  /// 配置只存在内存里，重启即丢。界面上已写明，不要在文档里把它说成「已保存」。
  void saveConfig(SyncConfig config) {
    _config = config;
  }

  /// 只看配置有没有填写，**不代表真的连得上**。它以前被界面当成「连接测试」，
  /// 但实现只是 `isEnabled` 是否为 true —— 名字比实现承诺得多，所以这里改名意图
  /// 靠注释兜住：真正的连通性检查要等有传输层。
  bool testConnection() {
    if (_config == null || !_config!.isEnabled) return false;
    return true;
  }

  /// **未实现。** 之前的版本在这里等 1 秒、把 [lastSync] 设成当前时间，界面随之
  /// 弹出「同步完成」—— 而数据一个字节都没离开过这台设备。那种「成功但是假的」
  /// 比根本没有这个功能更危险：用户会以为云端有备份，于是不再自己做备份。
  ///
  /// 现在明确抛出来，调用方要么处理、要么在界面上禁用入口（设置页已禁用）。
  /// 真正的实现需要一套传输层（对象存储 / WebDAV）与冲突解决，那是独立一轮的事；
  /// 现有 `kit-store` 的并发合并只能解决「同一台机器上多个进程」的冲突。
  Future<void> sync() async {
    throw UnimplementedError('云同步尚未实现：数据不会上传');
  }

  Future<void> uploadData(String path, String data) async {
    throw UnimplementedError('云同步尚未实现：数据不会上传');
  }

  Future<String?> downloadData(String path) async {
    throw UnimplementedError('云同步尚未实现：数据不会下载');
  }
}
