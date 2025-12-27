use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH, Duration};
use std::fs;
use serde::{Serialize, Deserialize};

// 1. 给 Entry 加上序列化能力
// 这里把 expires_at 改成了 u64，代表"过期的那个时间点"的毫秒时间戳
#[derive(Clone, Serialize, Deserialize, Debug)]
struct Entry {
    value: String,
    expires_at: Option<u64>, 
}

#[derive(Clone)]
pub struct Db {
    // HashMap 现在需要能被序列化，Key 是 String，Value 是 Entry
    state: Arc<Mutex<HashMap<String, Entry>>>,
    // 新增：用于通知后台任务关闭
    shutdown: Arc<Mutex<bool>>,
}

impl Db {
    // 初始化时尝试从文件加载
    pub fn new() -> Db {
        let data = match fs::read_to_string("dump.json") {
            Ok(json) => {
                let mut loaded_map: HashMap<String, Entry> = serde_json::from_str(&json).unwrap_or_default();
                
                // 获取当前时间
                let now = current_time_millis();
                
                // 过滤掉过期的 (使用 retain API)
                loaded_map.retain(|_, entry| {
                    match entry.expires_at {
                        Some(time) => time > now, // 大于当前时间才保留
                        None => true,
                    }
                });
                
                loaded_map
            },
            Err(_) => HashMap::new(),
        };

        let db = Db {
            state: Arc::new(Mutex::new(data)),
            shutdown: Arc::new(Mutex::new(false)),
        };
        
        // 启动后台清理任务
        db.spawn_cleanup_task();
        
        db
    }

    pub fn set(&self, key: String, value: String) {
        let mut state = self.state.lock().unwrap();
        state.insert(key, Entry {
            value,
            expires_at: None,
        });
        // 简单起见：每次修改都自动保存（生产环境不能这么做，太慢了）
        // 如果想手动保存，就把这就话删掉，只在 handle_command 里调 save
        self.save_to_disk(&state); 
    }

    pub fn get(&self, key: &str) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        
        if let Some(entry) = state.get(key).cloned() {
            // 检查过期逻辑
            if let Some(expires) = entry.expires_at {
                let now = current_time_millis();
                if now > expires {
                    state.remove(key);
                    // 删除后也要保存一下
                    self.save_to_disk(&state);
                    return None;
                }
            }
            return Some(entry.value);
        }
        None
    }

    pub fn expire(&self, key: &str, ms: u64) -> bool {
        let mut state = self.state.lock().unwrap();
        if let Some(entry) = state.get_mut(key) {
            let now = current_time_millis();
            entry.expires_at = Some(now + ms);
            self.save_to_disk(&state); // 保存状态
            return true;
        }
        false
    }

    // 删除 key
    pub fn del(&self, key: &str) -> bool {
        let mut state = self.state.lock().unwrap();
        let result = state.remove(key).is_some();
        if result {
            self.save_to_disk(&state); // 别忘了持久化
        }
        result
    }

    // 检查 key 是否存在
    pub fn exists(&self, key: &str) -> bool {
        let state = self.state.lock().unwrap();
        // 注意：这里也应该检查是否过期，严格来说需要复用 get 的逻辑
        // 但简单起见，我们只看 key 在不在 map 里
        state.contains_key(key)
    }

    // 获取 key 的数量
    pub fn dbsize(&self) -> usize {
        let state = self.state.lock().unwrap();
        state.len()
    }

    // 新增：手动保存功能
    // 注意：这个方法是私有的或者是给 set/expire 调用的，
    // 如果想实现 SAVE 命令，可以把参数去掉，在内部获取锁
    pub fn save(&self) {
        let state = self.state.lock().unwrap();
        self.save_to_disk(&state);
    }

    // 新增：启动后台清理任务
    fn spawn_cleanup_task(&self) {
        let state = self.state.clone();
        let shutdown = self.shutdown.clone();
        
        tokio::spawn(async move {
            loop {
                // 每隔 5 秒清理一次过期键
                tokio::time::sleep(Duration::from_secs(5)).await;
                
                // 检查是否需要退出
                if *shutdown.lock().unwrap() {
                    println!("[Cleanup Task] Shutting down...");
                    break;
                }
                
                // 执行清理
                let cleaned = cleanup_expired_keys(&state);
                if cleaned > 0 {
                    println!("[Cleanup Task] Removed {} expired keys", cleaned);
                }
            }
        });
    }

    // 新增：优雅关闭后台任务
    pub fn shutdown(&self) {
        *self.shutdown.lock().unwrap() = true;
    }

    // 内部辅助函数：写入磁盘
    fn save_to_disk(&self, state: &HashMap<String, Entry>) {
        // 1. 获取当前时间
        let now = current_time_millis();

        // 2. 创建一个临时的 HashMap，只包含未过期的数据
        let clean_data: HashMap<&String, &Entry> = state.iter()
            .filter(|(_, entry)| {
                match entry.expires_at {
                    Some(time) => time > now, // 还没到时间，保留
                    None => true,             // 永不过期，保留
                }
            })
            .collect();

        // 3. 序列化 clean_data
        let json = serde_json::to_string_pretty(&clean_data).unwrap();
        
        // 4. 写入文件
        let _ = fs::write("dump.json", json);
    }
}

// 辅助函数：获取当前 UNIX 时间戳 (毫秒)
fn current_time_millis() -> u64 {
    let start = SystemTime::now();
    let since_the_epoch = start
        .duration_since(UNIX_EPOCH)
        .expect("Time went backwards");
    since_the_epoch.as_millis() as u64
}

// 新增：清理过期键的函数
fn cleanup_expired_keys(state: &Arc<Mutex<HashMap<String, Entry>>>) -> usize {
    let mut state = state.lock().unwrap();
    let now = current_time_millis();
    
    // 找出所有过期的 key
    let expired_keys: Vec<String> = state
        .iter()
        .filter(|(_, entry)| {
            if let Some(expires) = entry.expires_at {
                now > expires
            } else {
                false
            }
        })
        .map(|(key, _)| key.clone())
        .collect();
    
    let count = expired_keys.len();
    
    // 删除过期的 key
    for key in expired_keys {
        state.remove(&key);
    }
    
    count
}
