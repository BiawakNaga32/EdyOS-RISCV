use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::sync::cell::KernelCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    AlreadyExists,
    NotADirectory,
    IsADirectory,
    NotEmpty,
    InvalidPath,
}

impl FsError {
    pub fn errno(self) -> isize {
        match self {
            FsError::NotFound => -2,       // ENOENT
            FsError::AlreadyExists => -17, // EEXIST
            FsError::NotADirectory => -20, // ENOTDIR
            FsError::IsADirectory => -21,  // EISDIR
            FsError::InvalidPath => -22,   // EINVAL
            FsError::NotEmpty => -39,      // ENOTEMPTY
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatInfo {
    pub is_dir: u32,
    pub _pad: u32,
    pub size: u64,
}

pub struct DirEntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub size: usize,
}

enum Node {
    File(Vec<u8>),
    Dir(BTreeMap<String, Node>),
}

impl Node {
    fn new_dir() -> Self {
        Node::Dir(BTreeMap::new())
    }

    fn stat(&self) -> StatInfo {
        match self {
            Node::File(data) => StatInfo {
                is_dir: 0,
                _pad: 0,
                size: data.len() as u64,
            },
            Node::Dir(entries) => StatInfo {
                is_dir: 1,
                _pad: 0,
                size: entries.len() as u64,
            },
        }
    }
}

struct RamFs {
    root: Option<Node>,
}

impl RamFs {
    const fn new() -> Self {
        Self { root: None }
    }

    fn init(&mut self) {
        self.root = Some(Node::new_dir());
    }

    fn root_ref(&self) -> &Node {
        self.root.as_ref().expect("RAMFS not initialized")
    }

    fn root_mut(&mut self) -> &mut Node {
        self.root.as_mut().expect("RAMFS not initialized")
    }

    fn traverse(&self, abs_path: &str) -> Result<&Node, FsError> {
        let mut cur = self.root_ref();
        for comp in path_components(abs_path) {
            match cur {
                Node::Dir(map) => {
                    cur = map.get(comp).ok_or(FsError::NotFound)?;
                }
                Node::File(_) => return Err(FsError::NotADirectory),
            }
        }
        Ok(cur)
    }

    fn traverse_mut(&mut self, abs_path: &str) -> Result<&mut Node, FsError> {
        let mut cur = self.root_mut();
        for comp in path_components(abs_path) {
            match cur {
                Node::Dir(map) => {
                    cur = map.get_mut(comp).ok_or(FsError::NotFound)?;
                }
                Node::File(_) => return Err(FsError::NotADirectory),
            }
        }
        Ok(cur)
    }

    fn parent_dir_mut<'a>(&'a mut self, abs_path: &'a str) -> Result<(&'a mut BTreeMap<String, Node>, &'a str), FsError> {
        let comps: Vec<&str> = path_components(abs_path).collect();
        if comps.is_empty() {
            return Err(FsError::InvalidPath);
        }
        let (leaf, parents) = comps.split_last().unwrap();
        let mut cur = self.root_mut();
        for &p in parents {
            match cur {
                Node::Dir(map) => {
                    cur = map.get_mut(p).ok_or(FsError::NotFound)?;
                }
                Node::File(_) => return Err(FsError::NotADirectory),
            }
        }
        match cur {
            Node::Dir(map) => Ok((map, *leaf)),
            Node::File(_) => Err(FsError::NotADirectory),
        }
    }
}

static RAMFS: KernelCell<RamFs> = KernelCell::new(RamFs::new());

fn path_components(abs_path: &str) -> impl Iterator<Item = &str> {
    abs_path.split('/').filter(|s| !s.is_empty())
}

/// Normalize a path (absolute or relative to `cwd`) into a canonical absolute path.
pub fn normalize_path(cwd: &str, path: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    if !path.starts_with('/') {
        for part in cwd.split('/').filter(|s| !s.is_empty()) {
            stack.push(part);
        }
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            name => stack.push(name),
        }
    }
    if stack.is_empty() {
        String::from("/")
    } else {
        let mut out = String::new();
        for comp in stack {
            out.push('/');
            out.push_str(comp);
        }
        out
    }
}

pub fn init() {
    RAMFS.get_mut().init();
}

pub fn mkdir(abs_path: &str) -> Result<(), FsError> {
    let (parent, name) = RAMFS.get_mut().parent_dir_mut(abs_path)?;
    if parent.contains_key(name) {
        return Err(FsError::AlreadyExists);
    }
    parent.insert(name.to_string(), Node::new_dir());
    Ok(())
}

pub fn write_all(abs_path: &str, data: &[u8]) -> Result<(), FsError> {
    let (parent, name) = RAMFS.get_mut().parent_dir_mut(abs_path)?;
    match parent.get_mut(name) {
        Some(Node::Dir(_)) => Err(FsError::IsADirectory),
        Some(Node::File(buf)) => {
            buf.clear();
            buf.extend_from_slice(data);
            Ok(())
        }
        None => {
            parent.insert(name.to_string(), Node::File(data.to_vec()));
            Ok(())
        }
    }
}

pub fn open_or_create(abs_path: &str, create: bool, truncate: bool) -> Result<bool, FsError> {
    let fs = RAMFS.get_mut();
    match fs.traverse_mut(abs_path) {
        Ok(Node::Dir(_)) => Ok(true),
        Ok(Node::File(buf)) => {
            if truncate {
                buf.clear();
            }
            Ok(false)
        }
        Err(FsError::NotFound) if create => {
            let (parent, name) = fs.parent_dir_mut(abs_path)?;
            parent.insert(name.to_string(), Node::File(Vec::new()));
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

pub fn read_at(abs_path: &str, offset: usize, dst: &mut [u8]) -> Result<usize, FsError> {
    match RAMFS.get().traverse(abs_path)? {
        Node::Dir(_) => Err(FsError::IsADirectory),
        Node::File(data) => {
            if offset >= data.len() {
                return Ok(0);
            }
            let avail = data.len() - offset;
            let n = avail.min(dst.len());
            dst[..n].copy_from_slice(&data[offset..offset + n]);
            Ok(n)
        }
    }
}

pub fn read_whole_file(abs_path: &str) -> Result<Vec<u8>, FsError> {
    match RAMFS.get().traverse(abs_path)? {
        Node::Dir(_) => Err(FsError::IsADirectory),
        Node::File(data) => Ok(data.clone()),
    }
}

pub fn write_at(abs_path: &str, offset: usize, src: &[u8], append: bool) -> Result<(usize, usize), FsError> {
    match RAMFS.get_mut().traverse_mut(abs_path)? {
        Node::Dir(_) => Err(FsError::IsADirectory),
        Node::File(data) => {
            let start = if append { data.len() } else { offset };
            let end = start + src.len();
            if end > data.len() {
                data.resize(end, 0);
            }
            data[start..end].copy_from_slice(src);
            Ok((src.len(), end))
        }
    }
}

pub fn stat(abs_path: &str) -> Result<StatInfo, FsError> {
    Ok(RAMFS.get().traverse(abs_path)?.stat())
}

pub fn is_dir(abs_path: &str) -> bool {
    matches!(RAMFS.get().traverse(abs_path), Ok(Node::Dir(_)))
}

pub fn readdir(abs_path: &str) -> Result<Vec<DirEntryInfo>, FsError> {
    match RAMFS.get().traverse(abs_path)? {
        Node::File(_) => Err(FsError::NotADirectory),
        Node::Dir(map) => {
            let mut entries = Vec::with_capacity(map.len());
            for (name, node) in map {
                let st = node.stat();
                entries.push(DirEntryInfo {
                    name: name.clone(),
                    is_dir: st.is_dir != 0,
                    size: st.size as usize,
                });
            }
            Ok(entries)
        }
    }
}

pub fn remove(abs_path: &str, recursive: bool) -> Result<(), FsError> {
    if abs_path == "/" {
        return Err(FsError::InvalidPath);
    }
    let (parent, name) = RAMFS.get_mut().parent_dir_mut(abs_path)?;
    match parent.get(name) {
        None => return Err(FsError::NotFound),
        Some(Node::Dir(children)) if !children.is_empty() && !recursive => {
            return Err(FsError::NotEmpty);
        }
        _ => {}
    }
    parent.remove(name);
    Ok(())
}

pub fn rename(src_abs: &str, dst_abs: &str) -> Result<(), FsError> {
    if src_abs == "/" || dst_abs == "/" || src_abs == dst_abs {
        return Err(FsError::InvalidPath);
    }
    // Prevent moving a directory inside itself
    if dst_abs.starts_with(src_abs) && dst_abs.as_bytes().get(src_abs.len()) == Some(&b'/') {
        return Err(FsError::InvalidPath);
    }

    // If destination is an existing directory, move inside it preserving basename
    let final_dst = if is_dir(dst_abs) {
        let base = path_components(src_abs).last().ok_or(FsError::InvalidPath)?;
        normalize_path(dst_abs, base)
    } else {
        dst_abs.to_string()
    };

    // Verify destination parent exists before removing source
    {
        let (dst_parent, dst_name) = RAMFS.get_mut().parent_dir_mut(&final_dst)?;
        if matches!(dst_parent.get(dst_name), Some(Node::Dir(_))) {
            return Err(FsError::IsADirectory);
        }
    }

    let node = {
        let (src_parent, src_name) = RAMFS.get_mut().parent_dir_mut(src_abs)?;
        src_parent.remove(src_name).ok_or(FsError::NotFound)?
    };

    let (dst_parent, dst_name) = RAMFS.get_mut().parent_dir_mut(&final_dst)?;
    dst_parent.insert(dst_name.to_string(), node);
    Ok(())
}
