//! Orca project-view-{config,item-page,query-fragments}.ts and project-graphql.ts.
//! MIT © 2026 Lovecast Inc. Supported here on github.com via the local gh account.
use super::*;
use serde_json::json;

const ERROR: &str = "Couldn’t read the GitHub project. Check gh sign-in and Projects access.";
pub(super) async fn graphql(query: &str, variables: Value) -> Result<Value, String> {
    super::super::graphql::execute(query, variables)
        .await
        .map_err(|_| ERROR.into())
}

const CONFIG: &str = r#"query($owner:String!, $num:Int!) {
  viewer { id login }
  owner: OWNER(login:$owner) {
    projectV2(number:$num) {
      id title url
      views(first:50) {
        pageInfo { hasNextPage }
        nodes { id number name filter }
      }
      fields(first:50) {
        pageInfo { hasNextPage }
        nodes {
          __typename
          ... on ProjectV2Field { id name dataType }
          ... on ProjectV2SingleSelectField {
            id name dataType
            options { id name }
          }
          ... on ProjectV2IterationField {
            id name dataType
            configuration {
              iterations { id title }
              completedIterations { id title }
            }
          }
        }
      }
    }
  }
}"#;
const PAGE: &str = r#"query($owner:String!, $num:Int!, $q:String!, $after:String) {
  viewer { id login }
  owner: OWNER(login:$owner) {
    projectV2(number:$num) {
      id url
      items(first:30,after:$after,query:$q,orderBy:{field:POSITION,direction:ASC}) {
        pageInfo { hasNextPage endCursor }
        nodes {
          ...ProjectItem
        }
      }
    }
  }
}
"#;
pub(super) const ITEM: &str = r#"fragment ProjectItem on ProjectV2Item {
          id updatedAt
          content {
            __typename
            ... on Issue { id number title url state repository { nameWithOwner } }
            ... on PullRequest { id number title url pullRequestState:state repository { nameWithOwner } }
          }
          fieldValues(first:100) {
            pageInfo { hasNextPage }
            nodes {
              ... on ProjectV2ItemFieldSingleSelectValue { field { ...FieldConfig } name optionId }
              ... on ProjectV2ItemFieldIterationValue    { field { ...FieldConfig } title iterationId }
              ... on ProjectV2ItemFieldTextValue         { field { ...FieldConfig } text }
              ... on ProjectV2ItemFieldNumberValue       { field { ...FieldConfig } number }
              ... on ProjectV2ItemFieldDateValue         { field { ...FieldConfig } date }
            }
          }
}
fragment FieldConfig on ProjectV2FieldConfiguration {
  ... on ProjectV2FieldCommon { id }
}"#;

impl Reference {
    pub(super) async fn config(&self) -> Result<Value, String> {
        graphql(
            &CONFIG.replace("OWNER", self.root),
            json!({"owner":self.owner,"num":self.number}),
        )
        .await
    }
    pub(super) async fn page(&self, filter: &str, after: Option<&str>) -> Result<Value, String> {
        graphql(
            &format!("{}\n{}", PAGE.replace("OWNER", self.root), ITEM),
            json!({"owner":self.owner,"num":self.number,"q":filter,"after":after}),
        )
        .await
    }
}
