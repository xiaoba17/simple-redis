use tokio::net::TcpStream;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use std::io::{self, Write};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stream = TcpStream::connect("127.0.0.1:6379").await?;
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut stdin = BufReader::new(tokio::io::stdin());
    
    let mut input = String::new();
    let mut response = String::new();

    println!("Connected to Simple-Redis!");

    loop {
        print!("> ");
        io::stdout().flush()?; // 刷新缓冲区显示提示符

        input.clear();
        stdin.read_line(&mut input).await?;
        
        let command = input.trim();
        if command.is_empty() {
            continue;
        }
        if command.eq_ignore_ascii_case("exit") {
            break;
        }

        // 发送命令 (记得补上换行符，因为 Server 是按行读的)
        let request = format!("{}\n", command);
        write_half.write_all(request.as_bytes()).await?;

        // 读取响应
        response.clear();
        let bytes = reader.read_line(&mut response).await?;
        if bytes == 0 {
            println!("Server closed connection");
            break;
        }

        print!("{}", response);
    }
    Ok(())
}