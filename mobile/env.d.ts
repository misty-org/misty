/// <reference types="uniwind/types" />
declare module "*.css";
declare module "*.png" {
  const picture: import("react-native").ImageSourcePropType;
  export default picture;
}
