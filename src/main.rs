use std::io::{self, Write};
use std::mem;
use std::fs::File;
use std::os::unix::fs::FileExt;

// Constants
const COLUMN_USERNAME_SIZE: usize = 32;
const COLUMN_EMAIL_SIZE: usize = 255;

const ID_SIZE: usize = mem::size_of::<u32>();
const USERNAME_SIZE: usize = COLUMN_USERNAME_SIZE;
const EMAIL_SIZE: usize = COLUMN_EMAIL_SIZE;

const ID_OFFSET: usize = 0;
const USERNAME_OFFSET: usize = ID_OFFSET + ID_SIZE;
const EMAIL_OFFSET: usize = USERNAME_OFFSET + USERNAME_SIZE;
const ROW_SIZE: usize = ID_SIZE + USERNAME_SIZE + EMAIL_SIZE;

const PAGE_SIZE: usize = 4096;
const TABLE_MAX_PAGES: usize = 100;
const ROWS_PER_PAGE: usize = PAGE_SIZE / ROW_SIZE;
const TABLE_MAX_ROWS: usize = ROWS_PER_PAGE * TABLE_MAX_PAGES;


// States and Errors
enum MetaCommandResult {
    Success,
    Exit,
}

enum MetaCommandError {
    UnrecognizedCommand
}

#[derive(Debug)]
enum StatementType {
    Insert,
    Select,
}

enum PrepareError {
    UnrecognizedStatement,
    MissingArguments,
    StringTooLongError,
    IDError,
}

enum ExecuteResult {
    Success,
    TableFull,
}

// Structs
struct Statement {
    s_type: StatementType,
    row_to_insert: Option<Row>,
}

#[derive(Debug)]
struct Row {
    id: u32,
    username: String,
    email: String,
}

struct Pager {
    file: File,
    file_length: u64,
    pages: [Option<Box<[u8; PAGE_SIZE]>>; TABLE_MAX_PAGES], 
}

impl Pager {
    fn pager_open(filename: &str) -> io::Result<Self> {
        let file = File::options().read(true).write(true).open(filename)?;
        let file_length = file.metadata()?.len();
        Ok(Pager {
            file,
            file_length,
            pages: std::array::from_fn(|_| None),
        })
    }
}

fn get_page(pager: &mut Pager, page_num: usize) -> &mut [u8; PAGE_SIZE] {
    if page_num > TABLE_MAX_PAGES {
        //todo: ErrorMessage
        panic!("table full: page overflow");
    }

    if pager.pages[page_num] == None {
        //Cache Miss
        let mut page = Box::new([0u8; PAGE_SIZE]);
        let mut num_pages = pager.file_length/ PAGE_SIZE as u64;

        if (pager.file_length % PAGE_SIZE as u64) > 0 {
            num_pages += 1;
        }

        if page_num as u64 <= num_pages {
            let offset: u64 = (page_num * PAGE_SIZE) as u64;
            let _ = pager.file.read_at(&mut *page, offset);
        }
        pager.pages[page_num] = Some(page);
    }

    // return page
    pager.pages[page_num].as_mut().unwrap()
}

fn pager_flush(pager: &Pager, page_num: usize, page_size: usize) {
    if pager.pages[page_num] == None {
        panic!("Tried to flush None page");
    }
    let page = pager.pages[page_num].as_ref().unwrap(); 
    let offset: u64 = (page_num * PAGE_SIZE) as u64;
    pager.file.write_at(&page[..page_size], offset).expect("flush write failed");
}

struct Table {
    num_rows: u64,
    pager: Pager
}

impl Table {
    fn db_open(filename: &str) -> io::Result<Self> {
        let pager = Pager::pager_open(filename).unwrap();
        let num_rows: u64 = pager.file_length / ROW_SIZE as u64;
        Ok(Table{
            num_rows,
            pager
        })
    }

    fn db_close(&self) {
        let num_full_pages = (self.num_rows / ROWS_PER_PAGE as u64) as usize;
        for page_num in 0..num_full_pages {
            pager_flush(&self.pager,page_num,PAGE_SIZE);
        };

        let num_additional_rows = (self.num_rows % ROWS_PER_PAGE as u64) as usize;
        let additional_size = num_additional_rows * ROW_SIZE;
        if num_additional_rows > 0 {
            let page_num = num_full_pages;
            pager_flush(&self.pager,page_num,additional_size);
        };
    }

    fn is_full(&self) -> bool {
        self.num_rows as usize >= TABLE_MAX_ROWS
    }

    fn row_slot(&mut self, row_num: u64) -> &mut [u8] {
        let row_num = row_num as usize;
        let page_num = row_num / ROWS_PER_PAGE;
        if page_num >= TABLE_MAX_PAGES {
            panic!("table full: page overflow");
        }

        let page = get_page(&mut self.pager, page_num); //TODO: Get Page with get_page using the Pager
        let row_offset = row_num % ROWS_PER_PAGE;
        let byte_offset = row_offset * ROW_SIZE;
        &mut page[byte_offset..byte_offset + ROW_SIZE]
    }

    fn row_slot_ro(&mut self, row_num: u64) -> &[u8] {
        let row_num = row_num as usize;
        let page_num = row_num / ROWS_PER_PAGE;
        let page = get_page(&mut self.pager, page_num); //TODO Get Page with get_page using the Pager
        let row_offset = row_num % ROWS_PER_PAGE;
        let byte_offset = row_offset * ROW_SIZE;
        & page[byte_offset..byte_offset + ROW_SIZE]
    }


}

impl Row{
    fn new(id: u32, username: String, email: String) -> Result<Self,PrepareError>{
        if username.len() > COLUMN_USERNAME_SIZE {
            return Err(PrepareError::StringTooLongError);
        }
        if email.len() > COLUMN_EMAIL_SIZE {
            return Err(PrepareError::StringTooLongError);
        }
        Ok(Row {id, username, email})
    }
}

fn serialize_row(src: &Row, dest: &mut [u8]) {
    dest[ID_OFFSET..ID_OFFSET + ID_SIZE].copy_from_slice(&src.id.to_le_bytes());

    let mut uname_buf = [0u8; USERNAME_SIZE];
    let uname_bytes = src.username.as_bytes();
    let copy_len = uname_bytes.len().min(USERNAME_SIZE);
    uname_buf[..copy_len].copy_from_slice(&uname_bytes[..copy_len]);
    dest[USERNAME_OFFSET..USERNAME_OFFSET+USERNAME_SIZE].copy_from_slice(&uname_buf);

    let mut email_buf = [0u8; EMAIL_SIZE];
    let email_bytes = src.email.as_bytes();
    let copy_len = email_bytes.len().min(EMAIL_SIZE);
    email_buf[..copy_len].copy_from_slice(&email_bytes[..copy_len]);
    dest[EMAIL_OFFSET..EMAIL_OFFSET+EMAIL_SIZE].copy_from_slice(&email_buf);
}

fn deserialize_row(src: &[u8]) -> Row {
    let mut id_bytes = [0u8;ID_SIZE];
    id_bytes.copy_from_slice(&src[ID_OFFSET..ID_OFFSET+ID_SIZE]);
    let id = u32::from_le_bytes(id_bytes);

    let uname_raw = &src[USERNAME_OFFSET..USERNAME_OFFSET + USERNAME_SIZE];
    let uname = String::from_utf8_lossy(uname_raw)
        .trim_end_matches('\0')
        .to_string();

    let email_raw = &src[EMAIL_OFFSET..EMAIL_OFFSET+EMAIL_SIZE];
    let email = String::from_utf8_lossy(email_raw)
        .trim_end_matches('\0')
        .to_string();

    Row { id, username: uname, email}
}

fn do_meta_command(s: &str) -> Result<MetaCommandResult, MetaCommandError>{

    match s.to_ascii_lowercase().as_str() {
        ".quit" | ".exit" => Ok(MetaCommandResult::Exit),
        ".success" => Ok(MetaCommandResult::Success),
        _ => Err(MetaCommandError::UnrecognizedCommand)
    }
}

fn prepare_statement(s: &str) -> Result<Statement, PrepareError>{
    let parts: Vec<&str> = s.split_whitespace().collect();
    match parts[0].to_ascii_lowercase().as_str() {
        "insert" => {
            if parts.len() < 4 {
                return Err(PrepareError::MissingArguments)
            }

            let id: u32 = match parts[1].parse() {
                Ok(v) => v,
                Err(_) => return Err(PrepareError::IDError),
            };

            let username = parts[2].to_string();
            let email = parts[3].to_string();

            let row = match Row::new(id,username,email) {
                Ok(r) => r,
                Err(e) => return Err(e),
            };

            let stmt = Statement {
                s_type: StatementType::Insert,
                row_to_insert: Some(row),
            };
            return Ok(stmt)

        },
        "select" => {
            return Ok( Statement{s_type:StatementType::Select,row_to_insert:None} )
        },
        _ => return Err(PrepareError::UnrecognizedStatement),
    }
}

fn execute_select(_stmt: &Statement, table: &mut Table) -> ExecuteResult {
    for i in 0..table.num_rows {
        let bytes = table.row_slot_ro(i);
        let row = deserialize_row(bytes);
        println!("({},{},{})", row.id, row.username, row.email);
    }
    ExecuteResult::Success
}

fn execute_insert(stmt: &Statement, table: &mut Table) -> ExecuteResult {
    if table.is_full() {
        return ExecuteResult::TableFull
    }

    let row = stmt
        .row_to_insert
        .as_ref()
        .expect("Insert must have row_to_insert");

    let slot = table.row_slot(table.num_rows);
    serialize_row(row, slot);
    table.num_rows += 1;

    return ExecuteResult::Success
}

fn execute_statement(stmt: &Statement, table: &mut Table) -> ExecuteResult{
    match stmt.s_type {
        StatementType::Insert => return execute_insert(stmt , table),
        StatementType::Select => return execute_select(stmt , table),
    };
}

fn main() {
    let filename = "mydb.db";

    // TODO: Use dp_open instead with the command line argument of the file.
    
    let mut table = match Table::db_open(&filename) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Failed to open databse: {e}");
            return;
        }
    };

    loop {
        // Prompt
        print!("philipp-db> ");
        io::stdout().flush().expect("flush failed");

        // Read input line
        let mut line = String::new();
        io::stdin()
            .read_line(&mut line)
            .expect("Failed to read line");
        
        let input = line.trim();
        if input.len() == 0 {
            continue;
        }
        if input.chars().next().unwrap() == '.' { // Meta Commands
            match do_meta_command(&input){
                Ok(MetaCommandResult::Success) => continue,
                Ok(MetaCommandResult::Exit) => {
                    table.db_close();
                    println!("Thanks for using philipp-db!");
                    break;
                },
                Err(MetaCommandError::UnrecognizedCommand) => {
                    println!("Unrecognized meta-command: {input}");
                    continue;
                },
            }
        } else if !input.is_empty(){ // SQL statements
            match prepare_statement(&input){
                Ok(stmt) => { 
                    match execute_statement(&stmt, &mut table){
                        ExecuteResult::Success => println!("Executed"),
                        ExecuteResult::TableFull => println!("Insert failed. Table is full.")
                    }
                },
                Err(PrepareError::UnrecognizedStatement) => {
                    println!("Unrecognized statement: {}", input);
                    continue;
                },
                Err(PrepareError::MissingArguments) => {
                    println!("Some arguments are Missing: {}", input);
                    continue;
                },
                Err(PrepareError::StringTooLongError) => {
                    println!("Some String is too long: {}", input);
                    continue;
                }
                Err(PrepareError::IDError) => {
                    println!("This ID is not allowed: {}", input);
                    continue;
                }
            }
        } else {
            continue;
        }
    }
}
